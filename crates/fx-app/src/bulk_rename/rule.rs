//! The rule chain as data: what the user edits and what is saved as a preset.

mod compiled;

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::Path;

pub(crate) use compiled::Subject;
pub use compiled::{ChainError, ChainErrorKind, CompiledChain};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertAt {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberMode {
    Start,
    End,
    ReplaceName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    Lower,
    Upper,
    Title,
    Sentence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtCase {
    Lower,
    Upper,
}

/// One rename rule. Rules run on the stem and keep the extension unless the rule says otherwise; a folder's
/// whole name is its stem. In a Number rule the value is `start + index * step` for the item's
/// 0-based index in the counter order; the `{n}` token is the 1-based index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Rule {
    Replace {
        find: String,
        replace: String,
        regex: bool,
        case_sensitive: bool,
        first_only: bool,
        include_ext: bool,
    },
    Insert {
        text: String,
        at: InsertAt,
    },
    Number {
        mode: NumberMode,
        start: u64,
        step: u64,
        digits: u8,
        separator: String,
    },
    Case {
        mode: CaseMode,
        include_ext: bool,
    },
    ExtensionCase {
        mode: ExtCase,
    },
}

impl Rule {
    pub fn default_replace() -> Self {
        Self::Replace {
            find: String::new(),
            replace: String::new(),
            regex: false,
            case_sensitive: false,
            first_only: false,
            include_ext: false,
        }
    }

    pub fn default_insert() -> Self {
        Self::Insert {
            text: String::new(),
            at: InsertAt::Start,
        }
    }

    pub fn default_number() -> Self {
        Self::Number {
            mode: NumberMode::End,
            start: 1,
            step: 1,
            digits: 3,
            separator: "_".to_owned(),
        }
    }

    pub fn default_case() -> Self {
        Self::Case {
            mode: CaseMode::Lower,
            include_ext: false,
        }
    }

    pub fn default_extension_case() -> Self {
        Self::ExtensionCase {
            mode: ExtCase::Lower,
        }
    }

    /// One fresh rule per kind, in the order of the "Add rule" menu.
    pub fn defaults() -> [Self; 5] {
        [
            Self::default_replace(),
            Self::default_insert(),
            Self::default_number(),
            Self::default_case(),
            Self::default_extension_case(),
        ]
    }
}

fn enabled() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub rule: Rule,
    #[serde(default = "enabled")]
    pub enabled: bool,
}

impl Step {
    pub fn new(rule: Rule) -> Self {
        Self {
            rule,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chain {
    pub steps: Vec<Step>,
}

/// Folder and file name of a path made of plain components, found without parsing it into components;
/// that parse costs more than the rest of a name's planning.
fn split_plain(path: &Path) -> Option<(&Path, &str)> {
    let text = path.to_str()?;
    let at = text
        .bytes()
        .rposition(|b| b == b'/' || (cfg!(windows) && b == b'\\'))?;
    let (dir, name) = (&text[..at], &text[at + 1..]);
    let plain = !dir.is_empty() && !dir.ends_with(':') && !matches!(name, "" | "." | "..");
    plain.then(|| (Path::new(dir), name))
}

/// The last path component, lossy only for names that are not valid Unicode.
pub(super) fn file_name(path: &Path) -> Cow<'_, str> {
    if let Some((_, name)) = split_plain(path) {
        return Cow::Borrowed(name);
    }
    let Some(name) = path.file_name() else {
        return Cow::Borrowed("");
    };
    name.to_str()
        .map_or_else(|| name.to_string_lossy(), Cow::Borrowed)
}

/// The containing folder, or an empty path when there is none.
pub(super) fn parent_dir(path: &Path) -> &Path {
    split_plain(path).map_or_else(|| path.parent().unwrap_or(Path::new("")), |(dir, _)| dir)
}
