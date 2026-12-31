//! Starting the processes of an entry. Blocks until they exit, so call it off the UI thread.

use super::expand::Invocation;
use crate::i18n::{t, tr};
use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Starts every invocation in `folder` and reaps them. Reports the first failure: a program that cannot
/// start, or with `wait` one that exits unsuccessfully.
pub(crate) fn run(
    name: &str,
    wait: bool,
    invocations: &[Invocation],
    folder: &Path,
    report: impl Fn(String),
) {
    let mut failed = false;
    // ponytail: one process per path at once; bound it if huge selections become a problem
    let mut children = Vec::new();
    for invocation in invocations {
        match spawn(invocation, folder) {
            Ok(child) => children.push(child),
            Err(error) => {
                report(tr(
                    "notice.menu_spawn_failed",
                    &[("name", name), ("error", &error.to_string())],
                ));
                failed = true;
                break;
            }
        }
    }
    for mut child in children {
        let status = child.wait();
        let unsuccessful = status.ok().filter(|status| !status.success());
        let Some(status) = unsuccessful.filter(|_| wait && !failed) else {
            continue;
        };
        let code = status
            .code()
            .map_or_else(|| status.to_string(), |c| c.to_string());
        report(tr("notice.menu_failed", &[("name", name), ("code", &code)]));
        failed = true;
    }
}

fn spawn(invocation: &Invocation, folder: &Path) -> io::Result<Child> {
    let mut command = if invocation.shell {
        refuse_unc(folder)?;
        shell(&invocation.argv[0])?
    } else {
        let program = resolve(&invocation.argv[0])?;
        if is_batch(&program) {
            refuse_unc(folder)?;
        }
        let mut command = Command::new(program);
        command.args(&invocation.argv[1..]);
        command
    };
    command
        .current_dir(folder)
        .envs(invocation.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // The browsed folder must never choose a program the child starts by name either.
    if let Ok(path) = env::join_paths(search_path()) {
        command.env("PATH", path);
    }
    hide_console(&mut command);
    command.spawn()
}

/// `cmd.exe` cannot work in a network folder and would silently run in `C:\Windows` instead.
fn refuse_unc(folder: &Path) -> io::Result<()> {
    match cfg!(windows) && is_unc(folder) {
        true => Err(io::Error::other(t("context_menu.unc_folder"))),
        false => Ok(()),
    }
}

/// `\\server\share`, also in its verbatim form, but no verbatim drive path.
pub(super) fn is_unc(folder: &Path) -> bool {
    let text = folder.as_os_str().to_string_lossy();
    let verbatim_or_device = text.starts_with(r"\\?\") || text.starts_with(r"\\.\");
    text.starts_with(r"\\?\UNC\") || (text.starts_with(r"\\") && !verbatim_or_device)
}

/// Run by `cmd.exe` even without `shell`.
pub(super) fn is_batch(program: &Path) -> bool {
    let batch = |ext: &OsStr| ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd");
    program.extension().is_some_and(batch)
}

#[cfg(not(windows))]
fn shell(script: &OsStr) -> io::Result<Command> {
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(script);
    Ok(command)
}

#[cfg(windows)]
fn shell(script: &OsStr) -> io::Result<Command> {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(fx_core::system_program("cmd.exe")?);
    let mut quoted = OsString::from("\"");
    quoted.push(script);
    quoted.push("\"");
    command.raw_arg("/D /S /C").raw_arg(quoted);
    Ok(command)
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    command
        .env("NoDefaultCurrentDirectoryInExePath", "1")
        .creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_: &mut Command) {}

/// The absolute entries of `PATH`: a relative one would be searched in the browsed folder.
fn search_path() -> Vec<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .collect()
}

fn resolve(program: &OsStr) -> io::Result<PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let not_found = || io::Error::from(io::ErrorKind::NotFound);
    if path.components().count() != 1 {
        return Err(not_found());
    }
    let names = candidates(program);
    search_path()
        .iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|file| is_program(file))
        .ok_or_else(not_found)
}

#[cfg(not(windows))]
fn candidates(program: &OsStr) -> Vec<OsString> {
    vec![program.to_owned()]
}

/// `code` is `code.cmd`; a file without an extension of that name is not runnable.
#[cfg(windows)]
fn candidates(program: &OsStr) -> Vec<OsString> {
    let extensions = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    let exact = Path::new(program).extension().map(|_| program.to_owned());
    let extended = extensions.split(';').filter(|e| !e.is_empty()).map(|ext| {
        let mut name = program.to_owned();
        name.push(ext);
        name
    });
    exact.into_iter().chain(extended).collect()
}

#[cfg(unix)]
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(file: &Path) -> bool {
    file.is_file()
}
