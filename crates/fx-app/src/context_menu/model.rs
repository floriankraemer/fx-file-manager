use super::placeholders::{KNOWN, vars};
use super::problem::Problem;
use crate::i18n::Language;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Icon names an entry may use; the UI maps each to an embedded icon.
pub const MENU_ICONS: [&str; 10] = [
    "command", "terminal", "code", "archive", "folder", "globe", "search", "copy", "server",
    "database",
];
/// Used without an icon and for a name not in [`MENU_ICONS`].
pub const DEFAULT_MENU_ICON: &str = MENU_ICONS[0];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Dir,
    /// The empty area of a folder.
    Background,
}

/// How many items must be selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Count {
    One,
    Many,
    #[default]
    Any,
}

impl Count {
    pub const ALL: [Count; 3] = [Self::Any, Self::One, Self::Many];

    pub(crate) fn allows(self, n: usize) -> bool {
        match self {
            Self::One => n == 1,
            Self::Many => n > 1,
            Self::Any => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Linux,
    Windows,
    Macos,
}

impl Os {
    pub const ALL: [Os; 3] = [Self::Linux, Self::Windows, Self::Macos];

    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MenuMatch {
    pub kind: Vec<Kind>,
    /// Extensions without the dot; empty allows every name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ext: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glob: Option<String>,
    pub count: Count,
    /// Empty means every system.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<Os>,
}

impl Default for MenuMatch {
    fn default() -> Self {
        Self {
            kind: vec![Kind::File, Kind::Dir],
            ext: Vec::new(),
            glob: None,
            count: Count::Any,
            os: Vec::new(),
        }
    }
}

/// One valid entry. Deserializing validates it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawEntry")]
pub struct MenuEntry {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Submenu the entry appears in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub command: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shell: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wait: bool,
    // Tables last: TOML writes values before tables.
    #[serde(rename = "match")]
    pub matches: MenuMatch,
    /// Language code such as `de` or `zh-CN` to label.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
}

impl MenuEntry {
    /// The label for `language`, else [`MenuEntry::label`].
    pub fn display_label(&self, language: Language) -> &str {
        let code = language_code(language.resolved());
        self.labels.get(&code).unwrap_or(&self.label)
    }

    /// Always a name from [`MENU_ICONS`].
    pub fn icon_name(&self) -> &'static str {
        let wanted = self.icon.as_deref().unwrap_or_default();
        let known = MENU_ICONS.iter().find(|name| **name == wanted);
        known.copied().unwrap_or(DEFAULT_MENU_ICON)
    }

    pub(crate) fn validate(&self) -> Result<(), Problem> {
        if self.label.trim().is_empty() {
            return Err(Problem::NoLabel);
        }
        if self.matches.kind.is_empty() {
            return Err(Problem::NoKind);
        }
        let Some((program, args)) = self.command.split_first() else {
            return Err(Problem::NoCommand);
        };
        if program.trim().is_empty() {
            return Err(Problem::NoCommand);
        }
        if self.shell {
            return check_script(&self.command.join(" "));
        }
        check_program(program)?;
        check_args(args)
    }
}

/// The key of `language` in [`MenuEntry::labels`]: its name in `settings.toml`.
pub(crate) fn language_code(language: Language) -> String {
    match toml::Value::try_from(language) {
        Ok(toml::Value::String(code)) => code,
        _ => String::new(),
    }
}

fn check_program(program: &str) -> Result<(), Problem> {
    if vars(program).next().is_some() {
        return Err(Problem::ProgramPlaceholder);
    }
    let has_separator = program.contains('/') || (cfg!(windows) && program.contains(['\\', ':']));
    // A settings file is shared between systems, so either system's absolute form passes.
    let bytes = program.as_bytes();
    let drive = bytes.len() > 2 && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    let absolute = Path::new(program).is_absolute()
        || program.starts_with('/')
        || program.starts_with(r"\\")
        || drive;
    match has_separator && !absolute {
        true => Err(Problem::RelativeProgram),
        false => Ok(()),
    }
}

fn check_args(args: &[String]) -> Result<(), Problem> {
    let all = || args.iter().flat_map(|arg| vars(arg));
    if let Some(unknown) = all().find(|name| !KNOWN.contains(name)) {
        return Err(Problem::UnknownPlaceholder(unknown.to_owned()));
    }
    if args
        .iter()
        .any(|arg| arg != "{paths}" && vars(arg).any(|name| name == "paths"))
    {
        return Err(Problem::PathsNotWhole);
    }
    let per_path = all().any(|name| matches!(name, "path" | "name" | "stem"));
    match per_path && all().any(|name| name == "paths") {
        true => Err(Problem::MixedPaths),
        false => Ok(()),
    }
}

/// File names must not become shell code, so scripts take them from the environment only.
/// `${name}` is the shell's own variable.
fn check_script(script: &str) -> Result<(), Problem> {
    let used = KNOWN.iter().any(|name| {
        let marker = format!("{{{name}}}");
        script
            .match_indices(&marker)
            .any(|(at, _)| !script[..at].ends_with('$'))
    });
    match used {
        true => Err(Problem::ShellPlaceholder),
        false => Ok(()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawEntry {
    #[serde(default)]
    label: String,
    icon: Option<String>,
    group: Option<String>,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    shell: bool,
    #[serde(default)]
    wait: bool,
    #[serde(default, rename = "match")]
    matches: MenuMatch,
    #[serde(default)]
    labels: BTreeMap<String, String>,
}

impl TryFrom<RawEntry> for MenuEntry {
    type Error = Problem;

    fn try_from(raw: RawEntry) -> Result<Self, Problem> {
        let entry = Self {
            label: raw.label,
            icon: raw.icon,
            group: raw.group,
            command: raw.command,
            shell: raw.shell,
            wait: raw.wait,
            matches: raw.matches,
            labels: raw.labels,
        };
        entry.validate()?;
        Ok(entry)
    }
}

/// An entry as found in a file. A broken one is kept as it was, so saving the settings loses nothing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum StoredEntry {
    Valid(MenuEntry),
    Broken(toml::Value),
}

impl From<toml::Value> for StoredEntry {
    fn from(value: toml::Value) -> Self {
        match MenuEntry::deserialize(value.clone()) {
            Ok(entry) => Self::Valid(entry),
            Err(_) => Self::Broken(value),
        }
    }
}

impl StoredEntry {
    pub fn entry(&self) -> Option<&MenuEntry> {
        match self {
            Self::Valid(entry) => Some(entry),
            Self::Broken(_) => None,
        }
    }

    /// Why a broken entry is not used.
    pub fn problem(&self) -> Option<Problem> {
        let Self::Broken(value) = self else {
            return None;
        };
        let syntax = |e: toml::de::Error| Problem::Syntax(e.message().to_owned());
        let checked = RawEntry::deserialize(value.clone()).map_err(syntax);
        checked.and_then(MenuEntry::try_from).err()
    }

    /// A name to list the entry by, broken or not.
    pub fn label(&self) -> &str {
        match self {
            Self::Valid(entry) => &entry.label,
            Self::Broken(value) => value
                .get("label")
                .and_then(toml::Value::as_str)
                .unwrap_or_default(),
        }
    }
}

/// Reads the `context_menu` value of a file. Anything but an array is one broken entry, never a broken file.
pub(crate) fn stored_entries(value: toml::Value) -> Vec<StoredEntry> {
    match value {
        toml::Value::Array(items) => items.into_iter().map(StoredEntry::from).collect(),
        other => vec![other.into()],
    }
}

pub(crate) fn deserialize_entries<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<StoredEntry>, D::Error> {
    toml::Value::deserialize(d).map(stored_entries)
}
