//! What the Properties window shows. The same rows are drawn on screen and written by "Copy all".

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    General,
    Permissions,
    Details,
}

impl TabKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => crate::t("props.tab.general"),
            // Windows calls the same thing "Security".
            Self::Permissions if cfg!(windows) => crate::t("props.tab.security"),
            Self::Permissions => crate::t("props.tab.permissions"),
            Self::Details => crate::t("props.tab.details"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub kind: TabKind,
    pub items: Vec<Item>,
}

/// One permission bit as a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub bit: u32,
    pub state: Tri,
}

/// A box over one or several entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tri {
    Off,
    On,
    /// The selected entries differ.
    Mixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Heading(String),
    Note {
        text: String,
        error: bool,
    },
    /// The editable name; `value` is the name on disk.
    Name {
        label: String,
        value: String,
    },
    /// A row that copies its value.
    Value {
        label: String,
        value: String,
        mono: bool,
    },
    /// A grid of boxes: one row per class, one column per right.
    Matrix {
        columns: Vec<String>,
        rows: Vec<(String, Vec<Check>)>,
        enabled: bool,
    },
    Checks {
        checks: Vec<(String, Check)>,
        enabled: bool,
    },
    /// One of a list; `hint` says why it is fixed.
    Choice {
        label: String,
        value: String,
        choices: Vec<(u32, String)>,
        enabled: bool,
        hint: Option<String>,
    },
    /// The mode as a number; `value` is empty while the entries differ.
    Octal {
        label: String,
        value: String,
        error: Option<String>,
        enabled: bool,
    },
    /// A single option of the apply.
    Toggle {
        label: String,
        checked: bool,
        enabled: bool,
    },
}

pub(crate) fn heading(key: &'static str) -> Item {
    Item::Heading(crate::t(key).to_owned())
}

pub(crate) fn note(text: String, error: bool) -> Item {
    Item::Note { text, error }
}

pub(crate) fn value(key: &'static str, value: impl Into<String>) -> Item {
    row(crate::t(key), value)
}

/// A value shown in the fixed-width font: paths, bit strings, options.
pub(crate) fn mono(key: &'static str, value: impl Into<String>) -> Item {
    Item::Value {
        label: crate::t(key).to_owned(),
        value: value.into(),
        mono: true,
    }
}

/// A row whose label is data, such as a file name or an attribute name.
pub(crate) fn row(label: impl Into<String>, value: impl Into<String>) -> Item {
    Item::Value {
        label: label.into(),
        value: value.into(),
        mono: false,
    }
}

impl Item {
    /// Label and value of rows that carry text.
    fn text_pair(&self) -> Option<(&str, &str)> {
        match self {
            Self::Name { label, value }
            | Self::Value { label, value, .. }
            | Self::Choice { label, value, .. } => Some((label, value)),
            Self::Octal { label, value, .. } if value.is_empty() => {
                Some((label, crate::t("props.mixed")))
            }
            Self::Octal { label, value, .. } => Some((label, value)),
            _ => None,
        }
    }
}

/// Every tab as plain text with the values in one column.
// ponytail: aligned by character count, so wide CJK labels drift; measure display width if that matters.
pub fn as_text(title: &str, tabs: &[Tab]) -> String {
    let pairs = || {
        tabs.iter()
            .flat_map(|t| &t.items)
            .filter_map(Item::text_pair)
    };
    let width = pairs()
        .map(|(label, _)| label.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    let mut lines = vec![one_line(title)];
    for tab in tabs {
        lines.push(String::new());
        lines.push(format!("[{}]", tab.kind.label()));
        let rows = tab.items.iter().filter_map(Item::text_pair);
        lines.extend(
            rows.map(|(label, value)| format!("{:<width$}{}", one_line(label), one_line(value))),
        );
    }
    lines.join("\n")
}

/// Names may hold line breaks and other control characters that would forge rows.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
