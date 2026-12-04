//! The address of an SMB share as the user types it, turned into the UNC form Windows connects to.

use super::percent_decode;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareError {
    Empty,
    /// Neither `\\server\share` nor `smb://server/share`.
    NotAShare,
    MissingShare,
    ControlCharacter,
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "the address is empty",
            Self::NotAShare => "an address looks like \\\\server\\share or smb://server/share",
            Self::MissingShare => "the address names a server but no share",
            Self::ControlCharacter => "the address contains a control character",
        })
    }
}

impl std::error::Error for ShareError {}

#[cfg(test)]
mod tests;

const SMB_SCHEME: &str = "smb://";

/// `smb://user@server/share/dir`, `//server/share` and `\\server\share` all become `\\server\share\dir` (`dir` only when given).
/// A user name inside an `smb://` address is dropped: credentials are asked for separately.
pub fn normalize_share(input: &str) -> Result<String, ShareError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(ShareError::Empty);
    }
    if text.chars().any(char::is_control) {
        return Err(ShareError::ControlCharacter);
    }
    let parts = share_parts(text)?;
    if parts.iter().any(|part| part.chars().any(char::is_control)) {
        return Err(ShareError::ControlCharacter);
    }
    match parts.as_slice() {
        [] => Err(ShareError::Empty),
        [_] => Err(ShareError::MissingShare),
        _ => Ok(format!(r"\\{}", parts.join(r"\"))),
    }
}

fn share_parts(text: &str) -> Result<Vec<String>, ShareError> {
    let is_url = text
        .get(..SMB_SCHEME.len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(SMB_SCHEME));
    let body = if is_url {
        percent_decode(&text[SMB_SCHEME.len()..])
    } else {
        text.strip_prefix(r"\\")
            .or_else(|| text.strip_prefix("//"))
            .ok_or(ShareError::NotAShare)?
            .to_owned()
    };
    let mut parts = body
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if is_url && let Some(server) = parts.first_mut() {
        *server = server.rsplit('@').next().unwrap_or(server).to_owned();
    }
    Ok(parts)
}
