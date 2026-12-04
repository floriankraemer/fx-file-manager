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

#[cfg(test)]
mod tests {
    use super::*;

    fn command(host: &str, port: Option<u16>, dir: &str) -> Option<Vec<String>> {
        ssh_terminal_command(host, port, &RemotePath::new(dir).unwrap())
    }

    fn strings(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    #[test]
    fn command_with_port_puts_the_port_before_the_separator() {
        assert_eq!(
            command("me@box", Some(2222), "/var/log").unwrap(),
            strings(&[
                "ssh",
                "-t",
                "-p",
                "2222",
                "--",
                "me@box",
                "cd '/var/log' && exec $SHELL -l"
            ])
        );
    }

    #[test]
    fn command_without_port_has_no_port_flag() {
        assert_eq!(
            command("box", None, "/").unwrap(),
            strings(&["ssh", "-t", "--", "box", "cd '/' && exec $SHELL -l"])
        );
    }

    #[test]
    fn the_port_in_the_host_text_is_used() {
        assert_eq!(
            command("me@box:2200", None, "/").unwrap()[2..4],
            strings(&["-p", "2200"])
        );
    }

    #[test]
    fn a_home_folder_expands_on_the_server() {
        assert!(
            command("h", None, "/~")
                .unwrap()
                .last()
                .unwrap()
                .starts_with("cd ~ &&")
        );
        assert!(
            command("h", None, "/~/my docs")
                .unwrap()
                .last()
                .unwrap()
                .starts_with("cd ~/'my docs' &&")
        );
    }

    #[test]
    fn single_quotes_in_folder_names_cannot_break_out() {
        let last = command("h", None, "/it's; rm -rf").unwrap().pop().unwrap();
        assert_eq!(last, "cd '/it'\\''s; rm -rf' && exec $SHELL -l");
    }

    #[test]
    fn an_unsafe_host_gives_no_command() {
        assert_eq!(command("-oProxyCommand=x", None, "/"), None);
        assert_eq!(command("", None, "/"), None);
    }
}
