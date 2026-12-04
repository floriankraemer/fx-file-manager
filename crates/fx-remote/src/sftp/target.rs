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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<Destination> {
        Destination::parse(text, None)
    }

    fn dest(user: Option<&str>, host: &str, port: Option<u16>) -> Option<Destination> {
        Some(Destination {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port,
        })
    }

    #[test]
    fn accepts_alias_host_user_and_port_forms() {
        assert_eq!(parse("work"), dest(None, "work", None));
        assert_eq!(
            parse(" host.example.com "),
            dest(None, "host.example.com", None)
        );
        assert_eq!(parse("me@host"), dest(Some("me"), "host", None));
        assert_eq!(parse("me@host:2222"), dest(Some("me"), "host", Some(2222)));
    }

    #[test]
    fn the_profile_port_wins_over_the_one_in_the_text() {
        assert_eq!(
            Destination::parse("me@host:22", Some(2200)),
            dest(Some("me"), "host", Some(2200))
        );
        assert_eq!(
            Destination::parse("host", Some(2200)),
            dest(None, "host", Some(2200))
        );
    }

    #[test]
    fn a_non_numeric_port_stays_part_of_the_host() {
        assert_eq!(parse("host:abc"), dest(None, "host:abc", None));
        assert_eq!(parse("fe80::1"), dest(None, "fe80::1", None));
    }

    #[test]
    fn text_that_ssh_could_read_as_an_option_is_refused() {
        for text in [
            "-oProxyCommand=x",
            "-p",
            "me@-host",
            "-me@host",
            "--",
            "-o x@h",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn empty_parts_and_whitespace_are_refused() {
        for text in [
            "",
            "  ",
            "@host",
            "me@",
            "me@ho st",
            "m e@host",
            "host:22 -x",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn ssh_argument_joins_user_and_host_without_the_port() {
        assert_eq!(parse("me@host:22").unwrap().ssh_argument(), "me@host");
        assert_eq!(parse("alias").unwrap().ssh_argument(), "alias");
    }
}
