//! The Sharing tab: what the system says about the folder and the rows made of it.

use super::edit::Pending;
use super::model::{Field, Item, Press, Switch, heading, mono, note, value};
use super::permissions;
use super::sharedraft::{self, ACCESS, Draft};
use super::subject::Subject;
use fx_core::meta::share::samba::{self, Access, Problem, Samba, Status};
use fx_core::meta::share::{Level, NativeShare, Runner, read_mac, read_windows};
use fx_core::meta::{Identity, ModeChange, current_user};
use std::path::Path;

/// The Linux facts the setup commands and network paths are made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Machine {
    pub host: String,
    pub user: String,
    /// In the group that may create usershares.
    pub member: bool,
    pub install: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Windows,
    Mac,
}

#[derive(Clone, Debug)]
pub(crate) enum Sharing {
    Samba(Samba, Machine),
    /// Read only; the error says why nothing could be read.
    Native(System, String, Result<NativeShare, String>),
}

/// Asks the system about the folder. Slow, so for worker threads only.
pub(super) fn read(runner: &dyn Runner, subject: &Subject, identity: &Identity) -> Sharing {
    let path = &subject.path;
    if cfg!(windows) {
        let host = std::env::var("COMPUTERNAME").unwrap_or_default();
        let share = read_windows(runner, path).map_err(|e| e.to_string());
        return Sharing::Native(System::Windows, host, share);
    }
    if cfg!(target_os = "macos") {
        return mac(runner, subject);
    }
    Sharing::Samba(samba::query(runner, path), machine(identity))
}

fn mac(runner: &dyn Runner, subject: &Subject) -> Sharing {
    let unix = subject.meta.as_ref().ok().and_then(|m| m.unix.as_ref());
    let owner = unix.map(|u| {
        let user = u.owner.as_deref().unwrap_or_default();
        (user, u.group.as_deref().unwrap_or_default(), u.mode)
    });
    let share = read_mac(runner, &subject.path, owner).map_err(|e| e.to_string());
    let host = runner.run("scutil", &["--get", "LocalHostName"]);
    let host = host.ok().filter(|o| o.ok).map(|o| o.stdout);
    let host = host.unwrap_or_default().trim().to_owned();
    Sharing::Native(System::Mac, host, share)
}

pub(super) fn machine(identity: &Identity) -> Machine {
    let read = |path| std::fs::read_to_string(Path::new(path)).unwrap_or_default();
    let member = identity
        .groups
        .iter()
        .any(|(_, name)| name.as_deref() == Some(samba::GROUP));
    Machine {
        host: read("/proc/sys/kernel/hostname").trim().to_owned(),
        user: current_user().unwrap_or_default(),
        member,
        install: samba::install_command(&read("/etc/os-release")),
    }
}

/// What the rows are made of besides the system's answer.
pub(super) struct View<'a> {
    pub subject: &'a Subject,
    pub identity: &'a Identity,
    pub pending: &'a Pending,
}

pub(super) fn items(sharing: Option<&Sharing>, view: &View) -> Vec<Item> {
    match sharing {
        None => vec![note(crate::t("props.share.loading").to_owned(), false)],
        Some(Sharing::Samba(samba, machine)) => samba_items(samba, machine, view),
        Some(Sharing::Native(system, host, share)) => native_items(*system, host, share),
    }
}

fn text(key: &'static str) -> String {
    crate::t(key).to_owned()
}

fn samba_items(samba: &Samba, machine: &Machine, view: &View) -> Vec<Item> {
    match &samba.status {
        Status::Ready => ready(samba, machine, view),
        Status::Missing => setup("props.share.missing", Some(machine.install), machine),
        Status::NotAllowed => setup("props.share.not_allowed", None, machine),
        Status::Unusable(reason) => {
            let message = crate::tr("props.share.unusable", &[("error", reason)]);
            vec![note(message, true)]
        }
    }
}

fn password_command(machine: &Machine) -> Item {
    let command = format!("sudo smbpasswd -a {}", samba::shell_word(&machine.user));
    mono("props.share.password", command)
}

/// Commands to copy; fx never runs them.
fn setup(reason: &'static str, install: Option<&str>, machine: &Machine) -> Vec<Item> {
    let mut items = vec![note(text(reason), false), heading("props.share.setup")];
    items.extend(install.map(|command| mono("props.share.install", command)));
    let user = samba::shell_word(&machine.user);
    let join = format!("sudo usermod -aG {} {user}", samba::GROUP);
    items.push(mono("props.share.join", join));
    items.push(password_command(machine));
    items.push(note(text("props.share.setup_hint"), false));
    items
}

fn ready(samba: &Samba, machine: &Machine, view: &View) -> Vec<Item> {
    let draft = sharedraft::draft(&view.subject.path, samba, &view.pending.share);
    let mut items = vec![
        heading("props.share.samba_heading"),
        Item::Switch {
            which: Switch::Share,
            label: text("props.share.enable"),
            checked: draft.shared,
            enabled: true,
        },
    ];
    if draft.shared {
        items.extend(settings(samba, &draft, view));
    }
    if let Some(share) = &samba.share {
        items.extend(network_paths(&machine.host, &share.settings.name));
    }
    items.extend(service(samba, machine));
    items
}

fn problem_text(problem: &Problem) -> String {
    match problem {
        Problem::Name => text("props.share.bad_name"),
        Problem::NameTaken => text("props.share.name_taken"),
        Problem::Comment => text("props.share.bad_comment"),
        Problem::User(user) => crate::tr("props.share.bad_user", &[("name", user)]),
        Problem::NoAccess => text("props.share.empty_access"),
        Problem::Path => text("props.share.bad_path"),
    }
}

/// The name and comment fields, each with what is wrong with it.
fn fields(samba: &Samba, draft: &Draft, view: &View) -> [Item; 2] {
    let problem = sharedraft::problem(&view.subject.path, samba, &view.pending.share);
    let field = |which, label, value: &str, own: &[Problem]| Item::Field {
        which,
        label: text(label),
        value: value.to_owned(),
        error: problem
            .as_ref()
            .filter(|p| own.contains(p))
            .map(problem_text),
    };
    let name_problems = [Problem::Name, Problem::NameTaken, Problem::Path];
    [
        field(
            Field::ShareName,
            "props.share.name",
            &draft.settings.name,
            &name_problems,
        ),
        field(
            Field::Comment,
            "props.share.comment",
            &draft.settings.comment,
            &[Problem::Comment],
        ),
    ]
}

pub(super) fn access_text(access: Access) -> String {
    let found = ACCESS.iter().find(|(a, _)| *a == access);
    found.map(|(_, key)| text(key)).unwrap_or_default()
}

/// The accounts, the level of the chosen one and the buttons around them.
fn members(draft: &Draft, view: &View) -> Vec<Item> {
    let access = &draft.settings.access;
    let chosen = sharedraft::selected(draft, &view.pending.share);
    let rows = access
        .iter()
        .map(|(user, level)| {
            let selected = chosen.is_some_and(|(name, _)| name == user);
            (user.clone(), access_text(*level), selected)
        })
        .collect();
    let mut items = vec![heading("props.share.who"), Item::Members { rows }];
    if let Some((_, level)) = chosen {
        items.push(Item::Level {
            label: text("props.share.selected"),
            value: access_text(*level),
            choices: (0..)
                .zip(ACCESS)
                .map(|(id, (_, k))| (id, text(k)))
                .collect(),
        });
        let remove = (Press::RemoveMember, text("props.sec.remove"), true);
        items.push(Item::Buttons(vec![remove]));
    }
    if access.is_empty() {
        items.push(note(problem_text(&Problem::NoAccess), true));
    }
    items.push(Item::AddMember);
    items
}

fn settings(samba: &Samba, draft: &Draft, view: &View) -> Vec<Item> {
    let mut items = fields(samba, draft, view).to_vec();
    items.extend(members(draft, view));
    if samba.guests_allowed {
        items.push(Item::Switch {
            which: Switch::Guest,
            label: text("props.share.guest"),
            checked: draft.settings.guest,
            enabled: true,
        });
    }
    if grant_offered(view.subject, view.identity, draft, view.pending.mode).is_some() {
        items.push(Item::Switch {
            which: Switch::Grant,
            label: text("props.share.grant"),
            checked: view.pending.share.grant,
            enabled: true,
        });
    }
    items
}

/// The mode before and the bits to add; `None` when the folder already allows enough or is not
/// the user's to change.
pub(super) fn grant_offered(
    subject: &Subject,
    identity: &Identity,
    draft: &Draft,
    mode_change: ModeChange,
) -> Option<(u32, ModeChange)> {
    let editable = permissions::editable(std::slice::from_ref(subject), identity)?;
    let mode = mode_change.apply(*editable.modes.first()?);
    let missing = sharedraft::needed_bits(&draft.settings.access) & !mode;
    let change = ModeChange {
        set: missing,
        clear: 0,
    };
    (draft.shared && missing != 0).then_some((mode, change))
}

/// A share name as part of a URL.
fn url_part(name: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~$".contains(&b);
    name.bytes()
        .map(|b| match plain(b) {
            true => char::from(b).to_string(),
            false => format!("%{b:02X}"),
        })
        .collect()
}

fn network_paths(host: &str, name: &str) -> [Item; 2] {
    let url = format!("smb://{host}.local/{}", url_part(name));
    let unc = format!(r"\\{host}\{name}");
    [
        mono("props.share.network_path", url),
        mono("props.share.windows_path", unc),
    ]
}

fn copy_path(host: &str, name: &str) -> Item {
    Item::CopyButton {
        label: text("props.share.copy_path"),
        value: format!("smb://{host}.local/{}", url_part(name)),
    }
}

fn service(samba: &Samba, machine: &Machine) -> Vec<Item> {
    let state = match samba.running {
        Some(true) => "props.share.running",
        Some(false) => "props.share.stopped",
        None => "props.share.installed",
    };
    let member = match machine.member {
        true => crate::tr("props.share.member", &[("group", samba::GROUP)]),
        false => text("props.share.may_share"),
    };
    let mut items = vec![
        heading("props.share.service"),
        value("props.share.samba", text(state)),
        value("props.share.account", member),
        password_command(machine),
    ];
    let shared = samba.share.as_ref();
    items.extend(shared.map(|s| copy_path(&machine.host, &s.settings.name)));
    items
}

fn level_text(level: Level) -> String {
    text(match level {
        Level::Full => "props.share.full",
        Level::Change => "props.share.change",
        Level::ReadWrite => "props.share.read_write",
        Level::Read => "props.share.read_only",
        Level::Write => "props.share.write_only",
        Level::NoAccess => "props.share.no_access",
        Level::Denied => "props.share.denied",
        Level::Special => "props.share.special",
    })
}

/// Whether the folder is shared, under which name and for whom.
fn state_rows(system: System, host: &str, share: &NativeShare) -> Vec<Item> {
    let shared = match share.name {
        Some(_) => "props.share.shared",
        None => "props.share.not_shared",
    };
    let mut items = vec![value("props.share.status", text(shared))];
    let Some(name) = &share.name else {
        return items;
    };
    let path = match system {
        System::Windows => format!(r"\\{host}\{name}"),
        System::Mac => format!("smb://{host}.local/{}", url_part(name)),
    };
    items.push(value("props.share.name", name.clone()));
    items.push(mono("props.share.network_path", path));
    if !share.access.is_empty() {
        items.push(heading("props.share.who"));
        let rows = share.access.iter();
        items.extend(rows.map(|(who, level)| super::model::row(who.clone(), level_text(*level))));
    }
    items
}

fn native_buttons(system: System, host: &str, share: Option<&NativeShare>) -> Vec<Item> {
    let button = |press, key| (press, text(key), true);
    let (buttons, hint) = match system {
        System::Windows => (
            vec![
                button(Press::SharingDialog, "props.share.dialog"),
                button(Press::NetworkCenter, "props.share.network_center"),
            ],
            "props.share.windows_hint",
        ),
        System::Mac => (
            vec![button(Press::SharingSettings, "props.share.settings")],
            "props.share.mac_hint",
        ),
    };
    let mut items = vec![Item::Buttons(buttons)];
    let name = share.and_then(|s| s.name.as_deref());
    let mac_name = name.filter(|_| system == System::Mac);
    items.extend(mac_name.map(|name| copy_path(host, name)));
    items.push(note(text(hint), false));
    items
}

fn native_items(system: System, host: &str, share: &Result<NativeShare, String>) -> Vec<Item> {
    let mut items = vec![heading(match system {
        System::Windows => "props.share.windows_heading",
        System::Mac => "props.share.mac_heading",
    })];
    match share {
        Ok(share) => {
            if let Some(on) = share.service_on {
                let state = if on {
                    "props.share.on"
                } else {
                    "props.share.off"
                };
                items.push(value("props.share.mac_service", text(state)));
            }
            items.extend(state_rows(system, host, share));
        }
        Err(error) => {
            let message = crate::tr("props.share.unusable", &[("error", error)]);
            items.push(note(message, true));
        }
    }
    items.extend(native_buttons(system, host, share.as_ref().ok()));
    items
}
