//! Named, colored groups of adjacent tabs, as in Firefox.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

/// The nine colors a group can have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupColor {
    Blue,
    Purple,
    Cyan,
    Orange,
    Yellow,
    Pink,
    Green,
    #[default]
    Gray,
    Red,
}

impl GroupColor {
    pub const ALL: [Self; 9] = [
        Self::Blue,
        Self::Purple,
        Self::Cyan,
        Self::Orange,
        Self::Yellow,
        Self::Pink,
        Self::Green,
        Self::Gray,
        Self::Red,
    ];
}

/// An open group. Its members are the tabs naming its id; they are adjacent and there is at least one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabGroup {
    /// Unique across windows and never reused.
    pub id: u64,
    pub name: String,
    pub color: GroupColor,
    pub collapsed: bool,
}

/// A closed group kept for later: only its folders, no history or selection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedGroup {
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub color: GroupColor,
    pub tabs: Vec<PathBuf>,
}

/// For hand-editable files: a value that does not parse becomes the default instead of failing the file.
pub(crate) fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = toml::Value::deserialize(deserializer)?;
    Ok(value.try_into().unwrap_or_default())
}
