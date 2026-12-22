//! Why a location, remote path or server id is rejected.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationError {
    EmptyPath,
    ControlCharacter,
    /// A single name that is empty, `.`, `..` or holds a `/`.
    InvalidName,
    /// A `%` that is not followed by two hex digits, or escapes that are not UTF-8.
    InvalidEscape,
    EscapesRoot,
    InvalidServerId,
    UnknownScheme(String),
    MissingScheme,
}

impl fmt::Display for LocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("the path is empty"),
            Self::ControlCharacter => f.write_str("the path contains a control character"),
            Self::InvalidName => f.write_str("a name is not empty, `.`, `..` or made with a `/`"),
            Self::InvalidEscape => f.write_str("the path holds an invalid `%` escape"),
            Self::EscapesRoot => f.write_str("the path leaves the root with `..`"),
            Self::InvalidServerId => {
                f.write_str("a server id is made of letters, digits, `.`, `-` and `_`")
            }
            Self::UnknownScheme(scheme) => write!(f, "unknown location scheme `{scheme}`"),
            Self::MissingScheme => {
                f.write_str("a remote location looks like `scheme://server/path`")
            }
        }
    }
}

impl std::error::Error for LocationError {}

#[cfg(test)]
mod tests {
    use super::LocationError as E;

    #[test]
    fn every_rejection_says_what_is_wrong() {
        let cases = [
            (E::EmptyPath, "empty"),
            (E::ControlCharacter, "control character"),
            (E::InvalidName, "a name is not"),
            (E::InvalidEscape, "escape"),
            (E::EscapesRoot, "leaves the root"),
            (E::InvalidServerId, "server id"),
            (E::UnknownScheme("gopher".into()), "`gopher`"),
            (E::MissingScheme, "scheme://server/path"),
        ];
        for (error, part) in cases {
            let text = error.to_string();
            assert!(text.contains(part), "{error:?}: {text}");
        }
    }
}
