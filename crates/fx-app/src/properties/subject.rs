//! Reading one selected entry, on a worker thread.

use crate::i18n::Language;
use fx_core::EntryKind;
use fx_core::meta::{self, EntryMeta, Globs, XdgDirs};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(crate) struct Subject {
    pub path: PathBuf,
    /// The translated reason when the entry cannot be read.
    pub meta: Result<EntryMeta, String>,
    pub type_text: String,
    pub opens_with: Option<String>,
}

impl Subject {
    pub fn name(&self) -> String {
        crate::ops::display_name(&self.path)
    }

    pub fn is_dir(&self) -> bool {
        self.meta.as_ref().is_ok_and(|m| m.kind == EntryKind::Dir)
    }
}

/// The freedesktop type database, for the systems that have one.
pub(crate) struct Types {
    dirs: XdgDirs,
    globs: Globs,
    lang: &'static str,
    described: HashMap<String, Option<String>>,
}

impl Types {
    pub fn system(language: Language) -> Self {
        let dirs = if cfg!(all(unix, not(target_os = "macos"))) {
            XdgDirs::from_env(|name| std::env::var_os(name))
        } else {
            XdgDirs::default()
        };
        Self::new(dirs, language)
    }

    pub fn new(dirs: XdgDirs, language: Language) -> Self {
        Self {
            globs: dirs.globs(),
            dirs,
            lang: locale(language),
            described: HashMap::new(),
        }
    }

    pub fn subject(&mut self, path: &Path) -> Subject {
        let meta = meta::read(path).map_err(|err| crate::ops::plain(&err));
        let kind = meta.as_ref().map(|m| m.kind).ok();
        let mime = self.mime(path, kind);
        let type_text = self.type_text(path, kind, mime.as_deref());
        let opens_with = mime
            .filter(|_| kind == Some(EntryKind::File))
            .and_then(|mime| self.dirs.default_app(&mime, self.lang));
        Subject {
            path: path.to_path_buf(),
            meta,
            type_text,
            opens_with,
        }
    }

    fn mime(&self, path: &Path, kind: Option<EntryKind>) -> Option<String> {
        if kind != Some(EntryKind::File) {
            return None;
        }
        let name = path.file_name()?.to_string_lossy();
        self.globs.mime_for(&name).map(str::to_owned)
    }

    fn type_text(&mut self, path: &Path, kind: Option<EntryKind>, mime: Option<&str>) -> String {
        match kind {
            Some(EntryKind::Dir) => crate::t("kind.folder").to_owned(),
            Some(EntryKind::Symlink) => crate::t("kind.symlink").to_owned(),
            Some(EntryKind::File) => self.file_type(path, mime),
            Some(EntryKind::Other) | None => crate::t("kind.misc").to_owned(),
        }
    }

    /// `Shell script (application/x-shellscript)`, or `SH file` without a type database.
    fn file_type(&mut self, path: &Path, mime: Option<&str>) -> String {
        if let Some(mime) = mime {
            let (dirs, lang) = (&self.dirs, self.lang);
            let description = self
                .described
                .entry(mime.to_owned())
                .or_insert_with(|| dirs.description(mime, lang));
            return match description {
                Some(text) => format!("{text} ({mime})"),
                None => mime.to_owned(),
            };
        }
        let extension = path.extension().map(|e| e.to_string_lossy().to_uppercase());
        match extension {
            Some(ext) => crate::tr("kind.file_of", &[("ext", &ext)]),
            None => crate::t("kind.file").to_owned(),
        }
    }
}

/// The language code the freedesktop files use.
fn locale(language: Language) -> &'static str {
    match language {
        Language::De => "de",
        Language::Es => "es",
        Language::Fr => "fr",
        Language::Uk => "uk",
        Language::Zh => "zh_CN",
        Language::En | Language::System => "en",
    }
}
