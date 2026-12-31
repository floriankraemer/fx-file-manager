use super::model::{Count, Kind, MenuEntry, MenuMatch, Os, language_code};
use super::problem::Problem;
use crate::i18n::Language;
use std::collections::BTreeMap;

/// The editing buffer of one entry: what the editor's widgets hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryForm {
    pub label: String,
    /// One per catalog language; empty means none.
    pub labels: Vec<(Language, String)>,
    /// A name from `MENU_ICONS`, or empty for the default.
    pub icon: String,
    pub group: String,
    pub file: bool,
    pub dir: bool,
    pub background: bool,
    /// Comma separated.
    pub ext: String,
    pub glob: String,
    pub count: Count,
    pub linux: bool,
    pub windows: bool,
    pub macos: bool,
    /// One argument per line.
    pub command: String,
    pub shell: bool,
    pub wait: bool,
    /// Labels for languages the form has no field for; kept as they are.
    other_labels: BTreeMap<String, String>,
}

impl Default for EntryForm {
    fn default() -> Self {
        Self {
            label: String::new(),
            labels: Language::CATALOGS.map(|l| (l, String::new())).to_vec(),
            icon: String::new(),
            group: String::new(),
            file: true,
            dir: true,
            background: false,
            ext: String::new(),
            glob: String::new(),
            count: Count::Any,
            linux: false,
            windows: false,
            macos: false,
            command: String::new(),
            shell: false,
            wait: false,
            other_labels: BTreeMap::new(),
        }
    }
}

impl From<&MenuEntry> for EntryForm {
    fn from(entry: &MenuEntry) -> Self {
        let m = &entry.matches;
        let mut other_labels = entry.labels.clone();
        let labels = Language::CATALOGS.map(|language| {
            let text = other_labels.remove(&language_code(language));
            (language, text.unwrap_or_default())
        });
        Self {
            label: entry.label.clone(),
            labels: labels.to_vec(),
            icon: entry.icon.clone().unwrap_or_default(),
            group: entry.group.clone().unwrap_or_default(),
            file: m.kind.contains(&Kind::File),
            dir: m.kind.contains(&Kind::Dir),
            background: m.kind.contains(&Kind::Background),
            ext: m.ext.join(", "),
            glob: m.glob.clone().unwrap_or_default(),
            count: m.count,
            linux: m.os.contains(&Os::Linux),
            windows: m.os.contains(&Os::Windows),
            macos: m.os.contains(&Os::Macos),
            command: entry.command.join("\n"),
            shell: entry.shell,
            wait: entry.wait,
            other_labels,
        }
    }
}

impl EntryForm {
    /// The entry the form describes, or why it is not one yet.
    pub fn to_entry(&self) -> Result<MenuEntry, Problem> {
        let mut labels = self.other_labels.clone();
        let filled = self.labels.iter().filter(|(_, text)| !text.is_empty());
        labels.extend(filled.map(|(l, text)| (language_code(*l), text.clone())));
        let entry = MenuEntry {
            label: self.label.clone(),
            icon: non_empty(&self.icon),
            group: non_empty(&self.group),
            command: self
                .command
                .lines()
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
            shell: self.shell,
            wait: self.wait,
            matches: self.matches(),
            labels,
        };
        entry.validate()?;
        Ok(entry)
    }

    fn matches(&self) -> MenuMatch {
        let kinds = [
            (self.file, Kind::File),
            (self.dir, Kind::Dir),
            (self.background, Kind::Background),
        ];
        let systems = [self.linux, self.windows, self.macos];
        let ext = self
            .ext
            .split(',')
            .map(|e| e.trim().trim_start_matches('.'));
        MenuMatch {
            kind: kinds.iter().filter(|k| k.0).map(|k| k.1).collect(),
            ext: ext.filter(|e| !e.is_empty()).map(str::to_owned).collect(),
            glob: non_empty(self.glob.trim()),
            count: self.count,
            os: Os::ALL
                .into_iter()
                .zip(systems)
                .filter_map(|(os, on)| on.then_some(os))
                .collect(),
        }
    }
}

fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}
