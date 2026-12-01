//! The Sharing tab over made-up system answers. Commands are faked; only temporary folders are written.

use super::super::sharing::{Machine, Sharing, System, machine as read_machine};
use super::super::{Field, Item, Press, Properties, Switch, TabKind};
use super::fixtures::{labelled, notes, value_of};
use crate::{t, tr};
use fx_core::meta::Identity;
use fx_core::meta::share::samba::{Access, Samba, Settings, Status, Usershare};
use fx_core::meta::share::{CommandOutput, Level, NativeShare, Runner};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Records every command; `refuses` makes the changing ones fail.
#[derive(Debug, Default)]
struct Fake {
    refuses: bool,
    calls: Mutex<Vec<String>>,
}

impl Runner for Fake {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<CommandOutput> {
        let call = format!("{program} {}", args.join(" "));
        let changes = call.contains(" add ") || call.contains(" delete ");
        self.calls.lock().unwrap().push(call);
        Ok(CommandOutput {
            ok: !(changes && self.refuses),
            stdout: String::new(),
            stderr: "refused".to_owned(),
        })
    }
}

impl Fake {
    fn changes(&self) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let changing = |c: &&String| c.contains(" add ") || c.contains(" delete ");
        calls.iter().filter(changing).cloned().collect()
    }
}

fn machine(member: bool) -> Machine {
    Machine {
        host: "box".into(),
        user: "alex".into(),
        member,
        install: "sudo apt install samba",
    }
}

fn samba() -> Samba {
    Samba {
        status: Status::Ready,
        share: None,
        all: Vec::new(),
        guests_allowed: false,
        running: Some(true),
    }
}

fn shared(path: &Path) -> Samba {
    let share = Usershare {
        path: path.to_str().unwrap().to_owned(),
        settings: Settings {
            name: "web site".into(),
            comment: "c".into(),
            access: vec![("Everyone".into(), Access::Read)],
            guest: false,
        },
    };
    Samba {
        share: Some(share.clone()),
        all: vec![share],
        ..samba()
    }
}

fn wait(properties: &mut Properties) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.busy() {
        assert!(Instant::now() < deadline, "did not settle");
        properties.poll();
        thread::sleep(Duration::from_millis(1));
    }
}

/// A window over `folder` that was told `sharing`.
fn open(folder: &Path, fake: &Arc<Fake>, sharing: Sharing) -> Properties {
    let properties = Properties::open(vec![folder.to_path_buf()], Arc::new(|| {})).unwrap();
    let mut properties = properties.with_commands(Arc::clone(fake) as Arc<dyn Runner>);
    wait(&mut properties);
    properties.sharing = Some(sharing);
    properties.rebuild(properties.totals());
    properties
}

fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("site");
    std::fs::create_dir(&site).unwrap();
    set_mode(&site, 0o700);
    (dir, site)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

fn editing(sharing: Samba) -> (tempfile::TempDir, Arc<Fake>, Properties) {
    let (dir, site) = folder();
    let fake = Arc::new(Fake::default());
    let properties = open(&site, &fake, Sharing::Samba(sharing, machine(true)));
    (dir, fake, properties)
}

fn items(properties: &Properties) -> &[Item] {
    let tab = properties
        .tabs()
        .iter()
        .find(|t| t.kind == TabKind::Sharing);
    &tab.expect("no sharing tab").items
}

fn switches(properties: &Properties) -> Vec<(Switch, bool)> {
    items(properties)
        .iter()
        .filter_map(|item| match item {
            Item::Switch { which, checked, .. } => Some((*which, *checked)),
            _ => None,
        })
        .collect()
}

fn members(properties: &Properties) -> Vec<(String, String, bool)> {
    let found = items(properties).iter().find_map(|item| match item {
        Item::Members { rows } => Some(rows.clone()),
        _ => None,
    });
    found.unwrap_or_default()
}

fn field_error(properties: &Properties, wanted: Field) -> Option<String> {
    items(properties).iter().find_map(|item| match item {
        Item::Field { which, error, .. } if *which == wanted => error.clone(),
        _ => None,
    })
}

fn apply(properties: &mut Properties) {
    properties.apply();
    wait(properties);
}

#[test]
fn only_a_single_folder_has_the_tab() {
    let (dir, site) = folder();
    let file = dir.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    for paths in [vec![file.clone()], vec![site, file]] {
        let mut properties = Properties::open(paths, Arc::new(|| {})).unwrap();
        wait(&mut properties);
        let mut kinds = properties.tabs().iter().map(|t| t.kind);
        assert!(!kinds.any(|k| k == TabKind::Sharing));
    }
}

#[test]
fn without_commands_the_window_still_answers() {
    let (_dir, site) = folder();
    let mut properties = Properties::open(vec![site], Arc::new(|| {})).unwrap();
    wait(&mut properties);
    assert!(!items(&properties).is_empty());
}

#[test]
fn an_unshared_folder_offers_only_the_switch() {
    let (_dir, _fake, properties) = editing(samba());
    assert_eq!(switches(&properties), [(Switch::Share, false)]);
    assert!(members(&properties).is_empty());
    assert!(!properties.can_apply());
}

#[test]
fn sharing_a_folder_runs_net_with_the_chosen_settings() {
    let (_dir, fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    properties.type_share(Field::Comment, "Our site");
    *properties.member_draft() = " sam ".into();
    properties.add_member();
    properties.set_member_access(1);
    assert_eq!(
        members(&properties),
        [
            ("Everyone".into(), t("props.share.read_only").into(), false),
            ("sam".into(), t("props.share.full").into(), true),
        ]
    );
    apply(&mut properties);
    let changes = fake.changes();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(changes[0].starts_with("net usershare add site "));
    assert!(changes[0].ends_with(" Our site Everyone:R,sam:F guest_ok=n"));
    assert_eq!(properties.error(), None);
}

#[test]
fn turning_the_switch_off_deletes_the_share() {
    let (_dir, site) = folder();
    let fake = Arc::new(Fake::default());
    let sharing = Sharing::Samba(shared(&site), machine(true));
    let mut properties = open(&site, &fake, sharing);
    assert_eq!(
        value_of(items(&properties), "props.share.network_path").as_deref(),
        Some("smb://box.local/web%20site")
    );
    assert_eq!(
        value_of(items(&properties), "props.share.windows_path").as_deref(),
        Some(r"\\box\web site")
    );
    assert!(!properties.can_apply());
    properties.switch(Switch::Share, false);
    apply(&mut properties);
    assert_eq!(fake.changes(), ["net usershare delete web site"]);
}

#[test]
fn undoing_a_change_leaves_nothing_to_apply() {
    let (_dir, _fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    assert!(properties.can_apply());
    properties.switch(Switch::Share, false);
    assert!(!properties.can_apply());
}

#[test]
fn bad_input_blocks_apply_and_says_why() {
    let (_dir, fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    properties.type_share(Field::ShareName, "-x");
    let error = field_error(&properties, Field::ShareName);
    assert_eq!(error.as_deref(), Some(t("props.share.bad_name")));
    assert!(!properties.can_apply());
    properties.confirm();
    assert!(!properties.should_close());
    properties.type_share(Field::ShareName, "ok");
    properties.type_share(Field::Comment, "-x");
    assert!(field_error(&properties, Field::Comment).is_some());
    for bad in ["-sam", "a,b", "a:F"] {
        *properties.member_draft() = bad.into();
        properties.add_member();
        assert!(properties.member_error().is_some(), "{bad}");
        assert_eq!(members(&properties).len(), 1);
    }
    apply(&mut properties);
    assert!(fake.changes().is_empty());
}

#[test]
fn a_name_of_another_folder_is_refused() {
    let (_dir, _fake, mut properties) = editing(shared(Path::new("/elsewhere")));
    properties.sharing = Some(Sharing::Samba(
        Samba {
            share: None,
            ..shared(Path::new("/elsewhere"))
        },
        machine(true),
    ));
    properties.switch(Switch::Share, true);
    properties.type_share(Field::ShareName, "Web Site");
    let error = field_error(&properties, Field::ShareName);
    assert_eq!(error.as_deref(), Some(t("props.share.name_taken")));
}

#[test]
fn accounts_can_be_selected_and_removed_and_not_doubled() {
    let (_dir, _fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    *properties.member_draft() = "EVERYONE".into();
    properties.add_member();
    assert_eq!(members(&properties).len(), 1);
    properties.set_member_access(7);
    properties.select_member("Everyone");
    properties.press(Press::RemoveMember);
    assert!(members(&properties).is_empty());
    properties.press(Press::RemoveMember);
    assert!(!properties.can_apply());
    let why = (t("props.share.empty_access").to_owned(), true);
    assert!(notes(items(&properties)).contains(&why));
    *properties.member_draft() = "sam".into();
    properties.add_member();
    assert!(properties.can_apply());
    assert!(!notes(items(&properties)).contains(&why));
}

#[test]
fn guests_are_offered_only_where_allowed() {
    let (_dir, _fake, mut properties) = editing(Samba {
        guests_allowed: true,
        ..samba()
    });
    properties.switch(Switch::Share, true);
    properties.switch(Switch::Guest, true);
    assert!(switches(&properties).contains(&(Switch::Guest, true)));
    let (_dir, _fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    assert!(
        !switches(&properties)
            .iter()
            .any(|(s, _)| *s == Switch::Guest)
    );
}

#[test]
fn a_refused_share_keeps_the_draft() {
    let (_dir, site) = folder();
    let fake = Arc::new(Fake {
        refuses: true,
        ..Fake::default()
    });
    let mut properties = open(&site, &fake, Sharing::Samba(samba(), machine(true)));
    properties.switch(Switch::Share, true);
    properties.confirm();
    wait(&mut properties);
    let message = tr("props.share.failed", &[("error", "refused")]);
    assert_eq!(properties.error(), Some(message.as_str()));
    assert!(!properties.should_close());
    assert!(properties.can_apply());
}

#[cfg(unix)]
mod grant {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn granting(refuses: bool) -> (tempfile::TempDir, std::path::PathBuf, Properties) {
        let (dir, site) = folder();
        let fake = Arc::new(Fake {
            refuses,
            ..Fake::default()
        });
        let mut properties = open(&site, &fake, Sharing::Samba(samba(), machine(true)));
        properties.switch(Switch::Share, true);
        (dir, site, properties)
    }

    #[test]
    fn it_is_off_until_ticked_and_leaves_permissions_alone() {
        let (_dir, site, mut properties) = granting(false);
        assert!(switches(&properties).contains(&(Switch::Grant, false)));
        apply(&mut properties);
        assert_eq!(properties.confirmation(), None);
        assert_eq!(mode(&site), 0o700);
    }

    #[test]
    fn it_asks_first_and_adds_only_what_the_accounts_need() {
        let (_dir, site, mut properties) = granting(false);
        properties.switch(Switch::Grant, true);
        properties.apply();
        let question = properties.confirmation().expect("a question");
        assert!(question.contains("drwx------"), "{question}");
        assert!(question.contains("drwxr-xr-x"), "{question}");
        properties.cancel_recursive();
        assert_eq!(mode(&site), 0o700);
        properties.apply();
        *properties.member_draft() = "sam".into();
        properties.add_member();
        assert_eq!(members(&properties).len(), 1, "a question is open");
        properties.confirm_recursive();
        wait(&mut properties);
        assert_eq!(mode(&site), 0o755);
    }

    #[test]
    fn a_failed_share_grants_nothing() {
        let (_dir, site, mut properties) = granting(true);
        properties.switch(Switch::Grant, true);
        properties.apply();
        properties.confirm_recursive();
        wait(&mut properties);
        assert!(properties.error().is_some());
        assert_eq!(mode(&site), 0o700);
    }

    #[test]
    fn it_is_not_offered_when_the_folder_already_allows_enough() {
        let (_dir, site) = folder();
        set_mode(&site, 0o755);
        let fake = Arc::new(Fake::default());
        let mut properties = open(&site, &fake, Sharing::Samba(samba(), machine(true)));
        properties.switch(Switch::Share, true);
        assert!(
            !switches(&properties)
                .iter()
                .any(|(s, _)| *s == Switch::Grant)
        );
    }
}

#[test]
fn missing_samba_and_membership_show_commands_to_copy() {
    let join = "sudo usermod -aG sambashare alex";
    for (status, install) in [(Status::Missing, true), (Status::NotAllowed, false)] {
        let (_dir, _fake, properties) = editing(Samba { status, ..samba() });
        let rows = items(&properties);
        assert_eq!(value_of(rows, "props.share.join").as_deref(), Some(join));
        assert_eq!(
            value_of(rows, "props.share.password").as_deref(),
            Some("sudo smbpasswd -a alex")
        );
        assert_eq!(value_of(rows, "props.share.install").is_some(), install);
        assert!(switches(&properties).is_empty());
        assert!(properties.copy_all().contains(join));
    }
}

#[test]
fn an_unusable_samba_says_why_and_changes_nothing() {
    let (_dir, fake, mut properties) = editing(Samba {
        status: Status::Unusable("disabled".into()),
        ..samba()
    });
    let message = tr("props.share.unusable", &[("error", "disabled")]);
    assert_eq!(notes(items(&properties)), [(message, true)]);
    properties.switch(Switch::Share, true);
    *properties.member_draft() = "sam".into();
    properties.add_member();
    assert!(!properties.can_apply());
    assert!(fake.changes().is_empty());
}

fn native(system: System, share: Result<NativeShare, String>) -> (tempfile::TempDir, Properties) {
    let (dir, site) = folder();
    let sharing = Sharing::Native(system, "box".into(), share);
    let properties = open(&site, &Arc::new(Fake::default()), sharing);
    (dir, properties)
}

fn buttons(properties: &Properties) -> Vec<Press> {
    let found = items(properties).iter().find_map(|item| match item {
        Item::Buttons(list) => Some(list.iter().map(|b| b.0).collect()),
        _ => None,
    });
    found.unwrap_or_default()
}

#[test]
fn a_windows_share_is_read_only_with_the_system_dialogs() {
    let share = NativeShare {
        name: Some("web".into()),
        access: vec![("Everyone".into(), Level::Read)],
        service_on: None,
    };
    let (_dir, properties) = native(System::Windows, Ok(share));
    let rows = items(&properties);
    assert_eq!(
        value_of(rows, "props.share.network_path").as_deref(),
        Some(r"\\box\web")
    );
    assert_eq!(
        labelled(rows, "Everyone").as_deref(),
        Some(t("props.share.read_only"))
    );
    assert_eq!(
        buttons(&properties),
        [Press::SharingDialog, Press::NetworkCenter]
    );
    assert!(switches(&properties).is_empty() && !properties.can_apply());
}

#[test]
fn a_mac_share_shows_the_service_and_offers_system_settings() {
    let share = NativeShare {
        name: Some("web".into()),
        access: Vec::new(),
        service_on: Some(false),
    };
    let (_dir, properties) = native(System::Mac, Ok(share));
    let rows = items(&properties);
    assert_eq!(
        value_of(rows, "props.share.mac_service").as_deref(),
        Some(t("props.share.off"))
    );
    assert_eq!(buttons(&properties), [Press::SharingSettings]);
    let copy = Item::CopyButton {
        label: t("props.share.copy_path").into(),
        value: "smb://box.local/web".into(),
    };
    assert!(rows.contains(&copy));
}

#[test]
fn an_unshared_or_unreadable_native_folder_has_no_path() {
    for share in [Ok(NativeShare::default()), Err("denied".to_owned())] {
        let failed = share.is_err();
        let (_dir, properties) = native(System::Mac, share);
        let rows = items(&properties);
        assert_eq!(value_of(rows, "props.share.network_path"), None);
        assert_eq!(notes(rows).iter().any(|(_, error)| *error), failed);
    }
}

#[test]
fn a_system_dialog_that_does_not_open_is_reported() {
    let (_dir, site) = folder();
    let fake = Arc::new(Fake::default());
    let sharing = Sharing::Native(System::Mac, "box".into(), Ok(NativeShare::default()));
    let mut properties = open(&site, &fake, sharing);
    properties.commands = Arc::new(fx_core::meta::share::NoRunner);
    properties.press(Press::SharingSettings);
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.error().is_none() {
        assert!(Instant::now() < deadline, "no report");
        properties.poll();
    }
}

#[test]
fn a_file_cannot_be_shared() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    let sharing = Sharing::Samba(samba(), machine(true));
    let mut properties = open(&file, &Arc::new(Fake::default()), sharing);
    properties.switch(Switch::Share, true);
    assert!(!properties.can_apply());
}

#[test]
fn the_chosen_account_is_marked_and_a_good_name_clears_the_error() {
    let (_dir, _fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    properties.add_member();
    assert_eq!(properties.member_error(), None, "nothing typed");
    *properties.member_draft() = "sam".into();
    properties.add_member();
    assert_eq!(properties.member_error(), None);
    let chosen = |p: &Properties| members(p).iter().map(|m| m.2).collect::<Vec<_>>();
    assert_eq!(chosen(&properties), [false, true]);
    properties.select_member("Everyone");
    assert_eq!(chosen(&properties), [true, false]);
}

#[test]
fn copied_text_has_the_switch_and_the_members() {
    let (_dir, _fake, mut properties) = editing(samba());
    let answer = |p: &Properties, label: &str| {
        let text = p.copy_all();
        let line = text.lines().find_map(|line| line.strip_prefix(label));
        line.map(|rest| rest.trim().to_owned())
    };
    let enable = t("props.share.enable");
    assert_eq!(answer(&properties, enable).as_deref(), Some(t("props.no")));
    properties.switch(Switch::Share, true);
    assert_eq!(answer(&properties, enable).as_deref(), Some(t("props.yes")));
    let level = answer(&properties, "Everyone");
    assert_eq!(level.as_deref(), Some(t("props.share.read_only")));
}

#[test]
fn the_service_section_tells_state_and_membership() {
    let cases = [
        (Some(true), true, "props.share.running"),
        (Some(false), false, "props.share.stopped"),
        (None, false, "props.share.installed"),
    ];
    for (running, member, state) in cases {
        let (_dir, site) = folder();
        let sharing = Sharing::Samba(Samba { running, ..samba() }, machine(member));
        let properties = open(&site, &Arc::new(Fake::default()), sharing);
        let rows = items(&properties);
        assert_eq!(
            value_of(rows, "props.share.samba").as_deref(),
            Some(t(state))
        );
        let account = match member {
            true => tr("props.share.member", &[("group", "sambashare")]),
            false => t("props.share.may_share").to_owned(),
        };
        assert_eq!(value_of(rows, "props.share.account"), Some(account));
    }
}

#[derive(Debug)]
struct Opener(bool);

impl Runner for Opener {
    fn run(&self, _program: &str, _args: &[&str]) -> io::Result<CommandOutput> {
        Ok(CommandOutput {
            ok: self.0,
            stdout: String::new(),
            stderr: "no such panel".to_owned(),
        })
    }
}

#[test]
fn only_a_refused_system_dialog_is_reported_with_its_reason() {
    for ok in [true, false] {
        let (_dir, mut properties) = native(System::Mac, Ok(NativeShare::default()));
        let opener = Arc::new(Opener(ok));
        properties.commands = Arc::clone(&opener) as Arc<dyn Runner>;
        properties.press(Press::SharingSettings);
        // The background thread holds the runner until it has sent its answer.
        let deadline = Instant::now() + Duration::from_secs(10);
        while Arc::strong_count(&opener) > 2 {
            assert!(Instant::now() < deadline, "did not finish");
            thread::sleep(Duration::from_millis(1));
        }
        properties.poll();
        let message = tr("props.share.open_failed", &[("error", "no such panel")]);
        assert_eq!(properties.error(), (!ok).then_some(message.as_str()));
    }
}

#[cfg(not(windows))]
#[test]
fn a_windows_dialog_that_cannot_be_shown_is_reported() {
    let (_dir, mut properties) = native(System::Windows, Ok(NativeShare::default()));
    properties.press(Press::SharingDialog);
    assert!(properties.error().is_some());
}

#[test]
fn only_members_of_the_samba_group_count_as_such() {
    let identity = |group: &str| Identity {
        uid: 1000,
        groups: vec![(1, Some(group.to_owned())), (2, None)],
    };
    assert!(read_machine(&identity("sambashare")).member);
    assert!(!read_machine(&identity("users")).member);
}

#[test]
fn an_account_is_not_added_while_a_change_is_being_made() {
    let (_dir, _fake, mut properties) = editing(samba());
    properties.switch(Switch::Share, true);
    *properties.member_draft() = "sam".into();
    let before = members(&properties).len();
    properties.confirming = true;
    properties.add_member();
    assert_eq!(members(&properties).len(), before);
    properties.confirming = false;
    properties.add_member();
    assert_eq!(members(&properties).len(), before + 1);
}

#[test]
fn a_folder_keeps_the_window_busy_until_its_sharing_is_read() {
    let (_dir, fake, mut properties) = editing(samba());
    assert!(!properties.busy());
    properties.sharing = None;
    assert!(properties.busy());
    drop(fake);
}
