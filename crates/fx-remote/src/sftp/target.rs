//! Splits the user's `host_or_alias` field into what `ssh` needs.

/// Where to connect. `host` may be an `~/.ssh/config` alias, in which case `ssh` fills in the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Destination {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
}

impl Destination {
    /// Accepts `alias`, `host`, `user@host` and `user@host:port`. A port in `profile_port` wins over one in the text.
    /// Returns `None` for text `ssh` could take for an option, such as `-oProxyCommand=...`.
    pub fn parse(text: &str, profile_port: Option<u16>) -> Option<Self> {
        let text = text.trim();
        let (user, host_port) = match text.split_once('@') {
            Some((user, rest)) => (Some(user), rest),
            None => (None, text),
        };
        let (host, text_port) = split_port(host_port);
        let safe = |part: &str| {
            !part.is_empty() && !part.starts_with('-') && !part.contains(char::is_whitespace)
        };
        if !safe(host) || !user.is_none_or(safe) {
            return None;
        }
        Some(Self {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port: profile_port.or(text_port),
        })
    }

    /// The single destination argument of `ssh`.
    pub fn ssh_argument(&self) -> String {
        match &self.user {
            Some(user) => format!("{user}@{}", self.host),
            None => self.host.clone(),
        }
    }
}

fn split_port(host_port: &str) -> (&str, Option<u16>) {
    let Some((host, port)) = host_port.rsplit_once(':') else {
        return (host_port, None);
    };
    match port.parse() {
        Ok(port) if !host.contains(':') => (host, Some(port)),
        _ => (host_port, None),
    }
}
