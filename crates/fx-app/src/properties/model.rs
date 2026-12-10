//! What the Properties window shows. The same rows are drawn on screen and written by "Copy all".

use fx_core::meta::{Right, Sid};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    General,
    Permissions,
    Sharing,
    Details,
}

impl TabKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => crate::t("props.tab.general"),
            // Windows calls the same thing "Security".
            Self::Permissions if cfg!(windows) => crate::t("props.tab.security"),
            Self::Permissions => crate::t("props.tab.permissions"),
            Self::Sharing => crate::t("props.tab.sharing"),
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

/// One account of an access list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountRow {
    pub sid: Sid,
    pub name: String,
    /// Its widest right, e.g. "Modify".
    pub summary: String,
    pub selected: bool,
}

/// An allow or deny box of a Windows right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RightBox {
    pub state: Tri,
    /// False when it is inherited or nothing can be changed.
    pub enabled: bool,
}

/// A button among the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Removes the shown account.
    Remove,
    /// The security dialog of the system.
    Advanced,
    /// Removes the download mark.
    Unblock,
    /// The same on macOS.
    RemoveQuarantine,
    /// Takes the shown account off the share.
    RemoveMember,
    /// The sharing dialog of Windows.
    SharingDialog,
    /// The Network and Sharing Center of Windows.
    NetworkCenter,
    /// The Sharing pane of macOS System Settings.
    SharingSettings,
}

/// A box of the Sharing tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Share,
    Guest,
    /// Also grant the folder permissions the accounts need.
    Grant,
}

/// A text field of the Sharing tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    ShareName,
    Comment,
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
    /// Entries that went wrong, each a path and the reason; a long list scrolls.
    Failures {
        rows: Vec<(String, String)>,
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
    /// Windows file attributes or macOS flags, each with whether it can be changed.
    Attributes {
        label: String,
        checks: Vec<(String, Check, bool)>,
    },
    /// The accounts of an access list; choosing one shows its rights.
    Accounts {
        rows: Vec<AccountRow>,
    },
    /// Allow and deny boxes per right.
    Rights {
        columns: Vec<String>,
        rows: Vec<(String, Right, [RightBox; 2])>,
    },
    /// The field that names an account to add.
    AddAccount,
    /// Each with its text and whether it can be pressed.
    Buttons(Vec<(Press, String, bool)>),
    Switch {
        which: Switch,
        label: String,
        checked: bool,
        enabled: bool,
    },
    Field {
        which: Field,
        label: String,
        value: String,
        error: Option<String>,
    },
    /// Name, level and whether it is selected, per account of the share.
    Members {
        rows: Vec<(String, String, bool)>,
    },
    /// The level of the selected account.
    Level {
        label: String,
        value: String,
        choices: Vec<(u32, String)>,
    },
    /// The field that names an account to share with.
    AddMember,
    /// A button that copies `value`.
    CopyButton {
        label: String,
        value: String,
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

/// Label and value of one line of "Copy all".
type Line<'a> = (Cow<'a, str>, Cow<'a, str>);

fn line<'a>(label: &'a str, value: &'a str) -> Line<'a> {
    (label.into(), value.into())
}

/// The names of the ticked boxes, and those on which the entries differ.
fn ticked<'a>(label: &'a str, checks: &[(String, Check, bool)]) -> Line<'a> {
    let named = checks
        .iter()
        .filter_map(|(name, check, _)| match check.state {
            Tri::On => Some(name.clone()),
            Tri::Mixed => Some(format!("{name} {}", crate::t("props.mixed"))),
            Tri::Off => None,
        });
    let text = named.collect::<Vec<_>>().join(", ");
    let text = if text.is_empty() {
        "—".to_owned()
    } else {
        text
    };
    (label.into(), text.into())
}

impl Item {
    /// What "Copy all" writes for the row.
    fn lines(&self) -> Vec<Line<'_>> {
        match self {
            Self::Name { label, value }
            | Self::Value { label, value, .. }
            | Self::Choice { label, value, .. }
            | Self::Field { label, value, .. } => vec![line(label, value)],
            Self::Switch { label, checked, .. } => {
                let answer = if *checked { "props.yes" } else { "props.no" };
                vec![line(label, crate::t(answer))]
            }
            Self::Failures { rows } => rows.iter().map(|(path, error)| line(error, path)).collect(),
            Self::Members { rows } => rows
                .iter()
                .map(|(name, level, _)| line(name, level))
                .collect(),
            Self::Octal { label, value, .. } if value.is_empty() => {
                vec![line(label, crate::t("props.mixed"))]
            }
            Self::Octal { label, value, .. } => vec![line(label, value)],
            Self::Attributes { label, checks } => vec![ticked(label, checks)],
            Self::Accounts { rows } => rows
                .iter()
                .map(|row| line(&row.name, &row.summary))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Every tab as plain text with the values in one column.
// ponytail: aligned by character count, so wide CJK labels drift; measure display width if that matters.
pub fn as_text(title: &str, tabs: &[Tab]) -> String {
    let all = || tabs.iter().flat_map(|t| &t.items).flat_map(Item::lines);
    let width = all()
        .map(|(label, _)| label.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    let mut lines = vec![one_line(title)];
    for tab in tabs {
        lines.push(String::new());
        lines.push(format!("[{}]", tab.kind.label()));
        let rows = tab.items.iter().flat_map(Item::lines);
        lines.extend(
            rows.map(|(label, value)| format!("{:<width$}{}", one_line(&label), one_line(&value))),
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
