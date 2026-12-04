//! Host aliases from `~/.ssh/config` for the Connect dialog.

use crate::settings::home_dir;
use std::fs;

/// Reads `~/.ssh/config`; no file or no home folder gives no hosts.
pub fn read_ssh_config_hosts() -> Vec<String> {
    let Some(path) = home_dir().map(|home| home.join(".ssh").join("config")) else {
        return Vec::new();
    };
    fs::read_to_string(path).map_or_else(|_| Vec::new(), |text| parse_ssh_config_hosts(&text))
}

/// The concrete names of the `Host` lines, in file order and without repeats.
/// Patterns (`*`, `?`) and negations (`!name`) are not hosts a user can open.
pub fn parse_ssh_config_hosts(text: &str) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for line in text.lines() {
        for name in host_names(line) {
            if !hosts.iter().any(|known| known == name) {
                hosts.push(name.to_owned());
            }
        }
    }
    hosts
}

fn host_names(line: &str) -> impl Iterator<Item = &str> {
    let line = line.split('#').next().unwrap_or_default().trim();
    let (keyword, names) = line
        .split_once(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or((line, ""));
    let is_host = keyword.eq_ignore_ascii_case("host");
    let names = names.trim_start_matches(['=', ' ', '\t']);
    names
        .split_whitespace()
        .filter(move |name| is_host && !name.contains(['*', '?', '!']))
}
