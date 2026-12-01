//! The freedesktop view of a file: MIME type by name, its description and the default application.
//! Everything is read from the XDG directories, which tests point at fixtures.

use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Data and configuration directories, most important first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XdgDirs {
    pub data: Vec<PathBuf>,
    pub config: Vec<PathBuf>,
}

/// The name patterns of the shared MIME database.
#[derive(Debug, Default)]
pub struct Globs(Vec<Glob>);

#[derive(Debug)]
struct Glob {
    weight: u32,
    mime: String,
    pattern: String,
    case_sensitive: bool,
}

impl XdgDirs {
    /// Applies the base directory specification to the environment `var` reads.
    pub fn from_env(var: impl Fn(&str) -> Option<OsString>) -> Self {
        let set = |name: &str| var(name).filter(|value| !value.is_empty());
        let home = set("HOME").map(PathBuf::from);
        let list = |own: &str, under_home: &str, rest: &str, fallback: &str| {
            let first = set(own)
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(under_home)));
            let others = set(rest).unwrap_or_else(|| fallback.into());
            let others: Vec<PathBuf> = std::env::split_paths(&others).collect();
            first.into_iter().chain(others).collect()
        };
        Self {
            data: list(
                "XDG_DATA_HOME",
                ".local/share",
                "XDG_DATA_DIRS",
                "/usr/local/share:/usr/share",
            ),
            config: list("XDG_CONFIG_HOME", ".config", "XDG_CONFIG_DIRS", "/etc/xdg"),
        }
    }

    pub fn globs(&self) -> Globs {
        let text: Vec<String> = self
            .data
            .iter()
            .filter_map(|dir| fs::read_to_string(dir.join("mime/globs2")).ok())
            .collect();
        Globs::parse(&text.join("\n"))
    }

    /// The human description of `mime`, in `lang` (such as `de` or `zh_CN`) when translated.
    pub fn description(&self, mime: &str, lang: &str) -> Option<String> {
        // The type becomes a file name, so it must not lead out of the database.
        let inside = Path::new(mime)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        if !inside {
            return None;
        }
        let file = format!("mime/{mime}.xml");
        let xml = self
            .data
            .iter()
            .find_map(|dir| fs::read_to_string(dir.join(&file)).ok())?;
        comment(&xml, &format!(" xml:lang=\"{lang}\"")).or_else(|| comment(&xml, ""))
    }

    /// The display name of the application that opens `mime` by default.
    pub fn default_app(&self, mime: &str, lang: &str) -> Option<String> {
        let applications = || self.data.iter().map(|dir| dir.join("applications"));
        let chosen = self
            .config
            .iter()
            .cloned()
            .chain(applications())
            .map(|dir| (dir.join("mimeapps.list"), "Default Applications"));
        let cached = applications().map(|dir| (dir.join("mimeinfo.cache"), "MIME Cache"));
        chosen.chain(cached).find_map(|(file, group)| {
            let ids = ini_value(&fs::read_to_string(file).ok()?, group, mime)?;
            ids.split(';').find_map(|id| self.app_name(id, lang))
        })
    }

    fn app_name(&self, id: &str, lang: &str) -> Option<String> {
        if id.is_empty() || id.contains('/') {
            return None;
        }
        let entry = self
            .data
            .iter()
            .find_map(|dir| fs::read_to_string(dir.join("applications").join(id)).ok())?;
        let name = |key: &str| ini_value(&entry, "Desktop Entry", key);
        name(&format!("Name[{lang}]")).or_else(|| name("Name"))
    }
}

/// The value of `key` in `[group]` of a desktop-style file.
fn ini_value(text: &str, group: &str, key: &str) -> Option<String> {
    let header = format!("[{group}]");
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim_end() == key)
        .map(|(_, value)| value.trim_start().to_owned())
        .filter(|value| !value.is_empty())
}

fn comment(xml: &str, attribute: &str) -> Option<String> {
    let open = format!("<comment{attribute}>");
    let (_, rest) = xml.split_once(&open)?;
    let (text, _) = rest.split_once("</comment>")?;
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    (!text.is_empty()).then_some(text)
}

impl Globs {
    /// `weight:type:pattern[:flags]` lines; others are skipped.
    // ponytail: only exact names and `*suffix` patterns, no content sniffing; use shared-mime-info if types go missing.
    pub fn parse(text: &str) -> Self {
        Self(text.lines().filter_map(parse_glob).collect())
    }

    /// The type of a file called `name`: heaviest pattern first, then the longest.
    pub fn mime_for(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .filter(|glob| glob.matches(name))
            .max_by_key(|glob| (glob.weight, glob.pattern.len()))
            .map(|glob| glob.mime.as_str())
    }
}

fn parse_glob(line: &str) -> Option<Glob> {
    if line.starts_with('#') {
        return None;
    }
    let mut fields = line.split(':');
    let weight = fields.next()?.parse().ok()?;
    let (mime, pattern) = (fields.next()?, fields.next()?);
    let case_sensitive = fields
        .next()
        .is_some_and(|f| f.split(',').any(|f| f == "cs"));
    Some(Glob {
        weight,
        mime: mime.to_owned(),
        pattern: pattern.to_owned(),
        case_sensitive,
    })
}

impl Glob {
    fn matches(&self, name: &str) -> bool {
        let fold = |text: &str| match self.case_sensitive {
            true => text.to_owned(),
            false => text.to_lowercase(),
        };
        let (name, pattern) = (fold(name), fold(&self.pattern));
        match pattern.strip_prefix('*') {
            Some(suffix) => name.ends_with(suffix),
            None => name == pattern,
        }
    }
}

#[cfg(test)]
mod tests;
