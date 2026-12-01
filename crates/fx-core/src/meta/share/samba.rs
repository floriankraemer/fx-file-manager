//! Samba usershares: folders a user shares without being an administrator (`net usershare`).

use super::{CommandOutput, Runner};
use std::io;
use std::path::Path;

/// The group Debian based systems allow to create usershares.
pub const GROUP: &str = "sambashare";
/// Characters Samba refuses in a share name, plus those that would break its share files.
const BAD_NAME: &[char] = &[
    '%', '<', '>', '*', '?', '|', '/', '\\', '+', '=', ';', ':', '"', ',', '[', ']',
];
/// Characters `net usershare` would read as part of the access list.
const BAD_USER: &[char] = &[',', ':', '='];
const NAME_LIMIT: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Full,
    Deny,
}

impl Access {
    fn letter(self) -> char {
        match self {
            Self::Read => 'R',
            Self::Full => 'F',
            Self::Deny => 'D',
        }
    }

    fn from_letter(letter: &str) -> Option<Self> {
        [Self::Read, Self::Full, Self::Deny]
            .into_iter()
            .find(|a| letter.eq_ignore_ascii_case(&a.letter().to_string()))
    }
}

/// What a share is set to, without its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: String,
    pub comment: String,
    pub access: Vec<(String, Access)>,
    pub guest: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usershare {
    pub path: String,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// There is no `net` command.
    Missing,
    /// The user may not create usershares.
    NotAllowed,
    /// Samba says why, e.g. usershares are disabled.
    Unusable(String),
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samba {
    pub status: Status,
    /// The share of the folder.
    pub share: Option<Usershare>,
    /// Every usershare of the machine, to keep names apart.
    pub all: Vec<Usershare>,
    pub guests_allowed: bool,
    /// `None` when it cannot be told.
    pub running: Option<bool>,
}

/// Why settings cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Name,
    /// Another folder is shared under the name.
    NameTaken,
    Comment,
    User(String),
    /// Samba reads an empty access list as read access for everyone.
    NoAccess,
    Path,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Add(Usershare),
    Delete(String),
}

#[derive(Debug)]
pub enum Error {
    Problem(Problem),
    /// What `net` answered.
    Command(String),
    Io(io::Error),
}

/// A failed apply; `changed` when an earlier step already took effect.
#[derive(Debug)]
pub struct Failure {
    pub changed: bool,
    pub error: Error,
}

pub fn valid_name(name: &str) -> bool {
    let plain = !name
        .chars()
        .any(|c| c.is_control() || BAD_NAME.contains(&c));
    let trimmed = name.trim() == name && !name.is_empty();
    plain && trimmed && !name.starts_with('-') && name.chars().count() <= NAME_LIMIT
}

/// A user or group, optionally with a domain: `sam`, `HOST\\sam`.
pub fn valid_user(name: &str) -> bool {
    let plain = !name
        .chars()
        .any(|c| c.is_control() || BAD_USER.contains(&c));
    plain && name.trim() == name && !name.is_empty() && !name.starts_with('-')
}

/// A comment is a positional argument, so it must not look like an option.
pub fn valid_comment(comment: &str) -> bool {
    !comment.starts_with('-') && !comment.chars().any(char::is_control)
}

/// A usable share name made from a folder name.
pub fn suggested_name(folder: &str) -> String {
    let cleaned: String = folder
        .chars()
        .map(|c| match c.is_control() || BAD_NAME.contains(&c) {
            true => '_',
            false => c,
        })
        .take(NAME_LIMIT)
        .collect();
    let name = cleaned.trim_start_matches(['-', ' ']).trim_end();
    match name.is_empty() {
        true => "share".to_owned(),
        false => name.to_owned(),
    }
}

/// The first thing wrong with the settings themselves.
pub fn check(settings: &Settings) -> Result<(), Problem> {
    if !valid_name(&settings.name) {
        return Err(Problem::Name);
    }
    if !valid_comment(&settings.comment) {
        return Err(Problem::Comment);
    }
    if settings.access.is_empty() {
        return Err(Problem::NoAccess);
    }
    match settings.access.iter().find(|(user, _)| !valid_user(user)) {
        Some((user, _)) => Err(Problem::User(user.clone())),
        None => Ok(()),
    }
}

/// Share names ignore case.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether `name` belongs to a share other than the one of `path` or the one called `current`.
pub fn name_taken(all: &[Usershare], name: &str, path: &Path, current: Option<&str>) -> bool {
    let ours = |share: &Usershare| {
        Path::new(&share.path) == path
            || current.is_some_and(|c| same_name(c, &share.settings.name))
    };
    all.iter()
        .any(|share| same_name(&share.settings.name, name) && !ours(share))
}

/// The steps from the share called `current` to `wanted`; `None` stops sharing.
/// A new name is added before the old one is removed, so a failure never unshares the folder.
pub fn plan(
    path: &Path,
    current: Option<&str>,
    all: &[Usershare],
    wanted: Option<&Settings>,
) -> Result<Vec<Step>, Problem> {
    let delete = |name: &str| Step::Delete(name.to_owned());
    let Some(wanted) = wanted else {
        return Ok(current.map(delete).into_iter().collect());
    };
    check(wanted)?;
    if name_taken(all, &wanted.name, path, current) {
        return Err(Problem::NameTaken);
    }
    let folder = path
        .to_str()
        .filter(|p| path.has_root() && !p.chars().any(char::is_control))
        .ok_or(Problem::Path)?;
    let mut steps = vec![Step::Add(Usershare {
        path: folder.to_owned(),
        settings: wanted.clone(),
    })];
    let old = current.filter(|old| !same_name(old, &wanted.name));
    steps.extend(old.map(delete));
    Ok(steps)
}

fn acl_text(access: &[(String, Access)]) -> String {
    access
        .iter()
        .map(|(user, access)| format!("{user}:{}", access.letter()))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_acl(text: &str) -> Vec<(String, Access)> {
    text.split(',')
        .filter_map(|entry| {
            let (user, letter) = entry.rsplit_once(':')?;
            Some((user.to_owned(), Access::from_letter(letter)?))
        })
        .collect()
}

/// The output of `net usershare info`: one `[name]` section per share.
pub fn parse_info(text: &str) -> Vec<Usershare> {
    let mut shares: Vec<Usershare> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            shares.push(Usershare {
                path: String::new(),
                settings: Settings {
                    name: name.to_owned(),
                    comment: String::new(),
                    access: Vec::new(),
                    guest: false,
                },
            });
            continue;
        }
        if let (Some(share), Some((key, value))) = (shares.last_mut(), line.split_once('=')) {
            set_field(share, key, value);
        }
    }
    shares.retain(|share| !share.path.is_empty());
    shares
}

fn set_field(share: &mut Usershare, key: &str, value: &str) {
    match key {
        "path" => share.path = value.to_owned(),
        "comment" => share.settings.comment = value.to_owned(),
        "usershare_acl" => share.settings.access = parse_acl(value),
        "guest_ok" => share.settings.guest = value.eq_ignore_ascii_case("y"),
        _ => {}
    }
}

fn status_of(failed: &CommandOutput) -> Status {
    let message = failed.stderr.trim();
    match message.to_lowercase().contains("permission") {
        true => Status::NotAllowed,
        false => Status::Unusable(message.to_owned()),
    }
}

fn list(runner: &dyn Runner) -> Result<Vec<Usershare>, Status> {
    match runner.run("net", &["usershare", "info", "--long"]) {
        Ok(output) if output.ok => Ok(parse_info(&output.stdout)),
        Ok(output) => Err(status_of(&output)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Status::Missing),
        Err(error) => Err(Status::Unusable(error.to_string())),
    }
}

fn guests_allowed(runner: &dyn Runner) -> bool {
    let args = ["-s", "--parameter-name=usershare allow guests"];
    runner
        .run("testparm", &args)
        .is_ok_and(|o| o.ok && o.stdout.trim().eq_ignore_ascii_case("yes"))
}

/// What Samba says about the folder at `path`.
pub fn query(runner: &dyn Runner, path: &Path) -> Samba {
    let mut samba = Samba {
        status: Status::Ready,
        share: None,
        all: Vec::new(),
        guests_allowed: false,
        running: None,
    };
    match list(runner) {
        Ok(all) => samba.all = all,
        Err(status) => {
            samba.status = status;
            return samba;
        }
    }
    samba.share = samba
        .all
        .iter()
        .find(|share| Path::new(&share.path) == path)
        .cloned();
    samba.guests_allowed = guests_allowed(runner);
    samba.running = runner.run("pgrep", &["-x", "smbd"]).ok().map(|o| o.ok);
    samba
}

fn run_step(runner: &dyn Runner, step: &Step) -> Result<(), Error> {
    let output = match step {
        Step::Delete(name) => runner.run("net", &["usershare", "delete", name]),
        Step::Add(share) => {
            let s = &share.settings;
            let acl = acl_text(&s.access);
            let guest = if s.guest { "guest_ok=y" } else { "guest_ok=n" };
            let args = [
                "usershare",
                "add",
                &s.name,
                &share.path,
                &s.comment,
                &acl,
                guest,
            ];
            runner.run("net", &args)
        }
    };
    let output = output.map_err(Error::Io)?;
    match output.ok {
        true => Ok(()),
        false => Err(Error::Command(output.stderr.trim().to_owned())),
    }
}

/// The steps of [`plan`] against the shares as they are now.
fn current_plan(
    runner: &dyn Runner,
    path: &Path,
    current: Option<&str>,
    wanted: Option<&Settings>,
) -> Result<Vec<Step>, Error> {
    // A name starting with '-' would be read as an option.
    if current.is_some_and(|name| name.starts_with('-')) {
        return Err(Error::Problem(Problem::Name));
    }
    let all = list(runner).map_err(|status| match status {
        Status::Unusable(message) => Error::Command(message),
        _ => Error::Io(io::ErrorKind::PermissionDenied.into()),
    })?;
    let guests = guests_allowed(runner);
    let wanted = wanted.map(|w| Settings {
        guest: w.guest && guests,
        ..w.clone()
    });
    plan(path, current, &all, wanted.as_ref()).map_err(Error::Problem)
}

/// Shares, changes or unshares the folder at `path`.
pub fn apply(
    runner: &dyn Runner,
    path: &Path,
    current: Option<&str>,
    wanted: Option<&Settings>,
) -> Result<(), Failure> {
    let failure = |changed, error| Failure { changed, error };
    let steps = current_plan(runner, path, current, wanted).map_err(|e| failure(false, e))?;
    for (done, step) in steps.iter().enumerate() {
        run_step(runner, step).map_err(|e| failure(done > 0, e))?;
    }
    Ok(())
}

/// The command that installs Samba, chosen by the text of `/etc/os-release`.
pub fn install_command(os_release: &str) -> &'static str {
    let ids: Vec<&str> = os_release
        .lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|value| value.trim_matches(['"', '\'']).split_whitespace())
        .collect();
    let is = |wanted: &[&str]| ids.iter().any(|id| wanted.contains(id));
    if is(&["fedora", "rhel", "centos"]) {
        return "sudo dnf install samba";
    }
    if is(&["arch"]) {
        return "sudo pacman -S samba";
    }
    if is(&["suse", "opensuse"]) {
        return "sudo zypper install samba";
    }
    "sudo apt install samba"
}

/// `name` as one word of a command the user pastes into a shell.
pub fn shell_word(name: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    match !name.is_empty() && !name.starts_with('-') && name.chars().all(safe) {
        true => name.to_owned(),
        false => format!("'{}'", name.replace('\'', r"'\''")),
    }
}

#[cfg(test)]
mod tests;
