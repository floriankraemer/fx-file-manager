//! Paths on a remote server: normalized, absolute, slash-separated UTF-8, independent of the host OS.

use crate::location_error::LocationError;
use crate::url_escape::{escape_segment, unescape_segment};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RemotePath(String);

impl RemotePath {
    pub fn root() -> Self {
        Self("/".to_owned())
    }

    /// Parses an absolute or root-relative path. `.` and empty segments are dropped, `..` pops a segment.
    pub fn new(text: &str) -> Result<Self, LocationError> {
        Self::root().join(text)
    }

    /// Appends the relative `text`. A leading slash is ignored, so the result always stays under `self`.
    pub fn join(&self, text: &str) -> Result<Self, LocationError> {
        if text.is_empty() {
            return Err(LocationError::EmptyPath);
        }
        if text.chars().any(char::is_control) {
            return Err(LocationError::ControlCharacter);
        }
        let mut segments: Vec<&str> = self.components().collect();
        for segment in text.split('/') {
            apply_segment(&mut segments, segment)?;
        }
        Ok(Self::from_segments(&segments))
    }

    /// Appends one entry name, which is never read as a path: `a/b`, `.` and `..` are refused.
    pub fn child(&self, name: &str) -> Result<Self, LocationError> {
        if matches!(name, "" | "." | "..") || name.contains('/') {
            return Err(LocationError::InvalidName);
        }
        self.join(name)
    }

    /// The path as it is written in a location URL: `%`, `\` and control characters of a name are escaped.
    pub fn to_url_path(&self) -> String {
        let escaped: Vec<String> = self.components().map(escape_segment).collect();
        format!("/{}", escaped.join("/"))
    }

    /// Reads [`RemotePath::to_url_path`] back. A literal `.` or `..` segment navigates, an escaped one is refused.
    pub fn from_url_path(text: &str) -> Result<Self, LocationError> {
        text.split('/')
            .try_fold(Self::root(), |path, segment| match segment {
                "" => Ok(path),
                "." | ".." => path.join(segment),
                name => path.child(&unescape_segment(name)?),
            })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|segment| !segment.is_empty())
    }

    pub fn file_name(&self) -> Option<&str> {
        self.components().last()
    }

    pub fn parent(&self) -> Option<Self> {
        let (parent, _) = self.0.rsplit_once('/').filter(|_| !self.is_root())?;
        Some(Self(
            if parent.is_empty() { "/" } else { parent }.to_owned(),
        ))
    }

    fn from_segments(segments: &[&str]) -> Self {
        Self(format!("/{}", segments.join("/")))
    }
}

fn apply_segment<'a>(segments: &mut Vec<&'a str>, segment: &'a str) -> Result<(), LocationError> {
    match segment {
        "" | "." => {}
        ".." => {
            segments.pop().ok_or(LocationError::EscapesRoot)?;
        }
        name => segments.push(name),
    }
    Ok(())
}

impl Serialize for RemotePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RemotePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests;

impl fmt::Display for RemotePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
