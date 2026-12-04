//! The command line behind "Open SSH terminal".

use super::target::Destination;
use fx_core::RemotePath;

/// `ssh -t [-p port] -- <destination> 'cd <dir> && exec $SHELL -l'`, program first.
/// `None` when `host_or_alias` is not something safe to hand to `ssh`.
/// A leading `~` component of `dir` expands on the server, as in the provider's own paths.
pub fn ssh_terminal_command(
    host_or_alias: &str,
    port: Option<u16>,
    dir: &RemotePath,
) -> Option<Vec<String>> {
    let destination = Destination::parse(host_or_alias, port)?;
    let mut command = vec!["ssh".to_owned(), "-t".to_owned()];
    if let Some(port) = destination.port {
        command.extend(["-p".to_owned(), port.to_string()]);
    }
    command.extend(["--".to_owned(), destination.ssh_argument()]);
    command.push(format!("cd {} && exec $SHELL -l", shell_path(dir)));
    Some(command)
}

fn shell_path(dir: &RemotePath) -> String {
    let mut components = dir.components().peekable();
    let home = components.next_if_eq(&"~").is_some();
    let rest: Vec<&str> = components.collect();
    match (home, rest.is_empty()) {
        (true, true) => "~".to_owned(),
        (true, false) => format!("~/{}", quote(&rest.join("/"))),
        (false, _) => quote(&format!("/{}", rest.join("/"))),
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}
