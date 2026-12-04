//! The rule chain as data: what the user edits and what is saved as a preset.

mod compiled;

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::Path;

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

/// The last path component, lossy only for names that are not valid Unicode.
pub(super) fn file_name(path: &Path) -> Cow<'_, str> {
    path.file_name()
        .map_or(Cow::Borrowed(""), |name| name.to_string_lossy())
}
