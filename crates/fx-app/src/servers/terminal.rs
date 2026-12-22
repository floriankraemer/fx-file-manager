//! Starting `ssh` in the platform's terminal program.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalOs {
    Linux,
    Windows,
    MacOs,
}

impl TerminalOs {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// Terminal programs in order of preference, each with the arguments that precede the command to run.
const LINUX_TERMINALS: [(&str, &[&str]); 7] = [
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("xterm", &["-e"]),
];

/// The program and arguments that open `ssh_command` in a terminal window. `None` when no terminal is available.
pub fn terminal_launch(
    os: TerminalOs,
    ssh_command: &[String],
    available: &dyn Fn(&str) -> bool,
) -> Option<Vec<String>> {
    match os {
        TerminalOs::Linux => linux_launch(ssh_command, available),
        TerminalOs::Windows => Some(windows_launch(ssh_command, available)),
        TerminalOs::MacOs => Some(macos_launch(ssh_command)),
    }
}

fn linux_launch(ssh: &[String], available: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let (program, lead) = LINUX_TERMINALS.iter().find(|(name, _)| available(name))?;
    let lead = lead.iter().map(|arg| (*arg).to_owned());
    Some(
        std::iter::once((*program).to_owned())
            .chain(lead)
            .chain(ssh.iter().cloned())
            .collect(),
    )
}

fn windows_launch(ssh: &[String], available: &dyn Fn(&str) -> bool) -> Vec<String> {
    if available("wt.exe") {
        return std::iter::once("wt.exe".to_owned())
            .chain(ssh.iter().cloned())
            .collect();
    }
    ["cmd.exe", "/c", "start", ""]
        .map(str::to_owned)
        .into_iter()
        .chain(ssh.iter().cloned())
        .collect()
}

fn macos_launch(ssh: &[String]) -> Vec<String> {
    let line = ssh
        .iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let escaped = line.replace('\\', "\\\\").replace('"', "\\\"");
    vec![
        "osascript".to_owned(),
        "-e".to_owned(),
        format!("tell application \"Terminal\" to do script \"{escaped}\""),
        "-e".to_owned(),
        "tell application \"Terminal\" to activate".to_owned(),
    ]
}

fn shell_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

/// Whether an executable called `name` lies in a `PATH` directory.
pub fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| Path::new(&dir).join(name).is_file())
}

/// Starts the terminal without waiting for it. `NotFound` when no terminal program is available.
pub fn launch_terminal(ssh_command: &[String]) -> io::Result<()> {
    spawn_detached(terminal_launch(
        TerminalOs::current(),
        ssh_command,
        &on_path,
    ))
}

fn spawn_detached(argv: Option<Vec<String>>) -> io::Result<()> {
    let argv = argv.ok_or(io::ErrorKind::NotFound)?;
    let program = fx_core::system_program(&argv[0]).unwrap_or_else(|_| PathBuf::from(&argv[0]));
    let mut child = Command::new(program)
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_terminal_nothing_is_started() {
        let err = spawn_detached(None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_chosen_program_is_started_with_its_arguments() {
        // This test binary stands in for the terminal: the argument is a test filter that matches nothing.
        let stand_in = std::env::current_exe().unwrap().display().to_string();
        let argv = vec![stand_in, "fx-no-such-test".to_owned()];
        assert!(spawn_detached(Some(argv)).is_ok());
    }

    #[test]
    fn only_files_on_the_path_are_found() {
        assert!(!on_path("fx-no-such-terminal"));
    }

    #[test]
    fn the_current_system_is_the_one_compiled_for() {
        let os = TerminalOs::current();
        assert_eq!(os == TerminalOs::Windows, cfg!(windows));
        assert_eq!(os == TerminalOs::MacOs, cfg!(target_os = "macos"));
    }
}
