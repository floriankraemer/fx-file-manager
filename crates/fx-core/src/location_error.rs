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
