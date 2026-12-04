//! Drive's data model as this provider presents it: items, display names, export formats, times.

use fx_core::EntryKind;
use serde::Deserialize;
use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(super) const MY_DRIVE: &str = "My Drive";
pub(super) const SHARED_DRIVES: &str = "Shared drives";
pub(super) const SHARED_WITH_ME: &str = "Shared with me";

/// Ids of the virtual folders. Drive ids never start with `@`.
pub(super) const ROOT_ID: &str = "@root";
pub(super) const SHARED_DRIVES_ID: &str = "@shared-drives";
pub(super) const SHARED_WITH_ME_ID: &str = "@shared-with-me";
/// Drive's own alias for the root folder of My Drive.
pub(super) const MY_DRIVE_ID: &str = "root";

pub(super) const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const SHORTCUT_MIME: &str = "application/vnd.google-apps.shortcut";
const NATIVE_PREFIX: &str = "application/vnd.google-apps.";

pub(super) const FILE_FIELDS: &str = "id,name,mimeType,size,createdTime,modifiedTime,parents,shortcutDetails(targetId,targetMimeType)";

/// A slash would split the name into two path segments; U+2215 looks the same.
const SLASH_LOOKALIKE: char = '\u{2215}';

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DriveFile {
    id: String,
    name: String,
    mime_type: String,
    size: Option<String>,
    created_time: Option<String>,
    modified_time: Option<String>,
    #[serde(default)]
    parents: Vec<String>,
    shortcut_details: Option<ShortcutDetails>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShortcutDetails {
    target_id: String,
    target_mime_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SharedDrive {
    id: String,
    name: String,
    created_time: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FileList {
    pub next_page_token: Option<String>,
    #[serde(default)]
    pub files: Vec<DriveFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DriveList {
    pub next_page_token: Option<String>,
    #[serde(default)]
    pub drives: Vec<SharedDrive>,
}

/// How a Google-native document leaves Drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Export {
    pub mime: &'static str,
    pub extension: &'static str,
}

fn export_for(mime: &str) -> Option<Export> {
    let (mime, extension) = match mime {
        "application/vnd.google-apps.document" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "docx",
        ),
        "application/vnd.google-apps.spreadsheet" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "xlsx",
        ),
        "application/vnd.google-apps.presentation" => (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "pptx",
        ),
        "application/vnd.google-apps.drawing" => ("image/png", "png"),
        _ => return None,
    };
    Some(Export { mime, extension })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemKind {
    Folder,
    /// A link to a folder. Listing it lists the target; a recursive copy must skip it.
    FolderShortcut,
    File,
    /// A Google document: readable only through export, never overwritten.
    Export(Export),
    /// Forms, sites and other native types that have no export.
    Opaque,
}

impl ItemKind {
    fn of(mime: &str, shortcut: bool) -> Self {
        if mime == FOLDER_MIME {
            return if shortcut {
                Self::FolderShortcut
            } else {
                Self::Folder
            };
        }
        if let Some(export) = export_for(mime) {
            return Self::Export(export);
        }
        if mime.starts_with(NATIVE_PREFIX) {
            return Self::Opaque;
        }
        Self::File
    }

    pub fn is_container(self) -> bool {
        matches!(self, Self::Folder | Self::FolderShortcut)
    }

    /// Folder shortcuts are reported as links, like symlinks on disk.
    pub fn entry_kind(self) -> EntryKind {
        match self {
            Self::Folder => EntryKind::Dir,
            Self::FolderShortcut => EntryKind::Symlink,
            Self::File | Self::Export(_) => EntryKind::File,
            Self::Opaque => EntryKind::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    /// The entry itself: what rename, move and trash act on.
    pub id: String,
    /// What reads and listings use. Differs from `id` for a shortcut.
    pub content_id: String,
    pub parent_id: String,
    /// The name shown in paths, unique within its folder.
    pub name: String,
    pub kind: ItemKind,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    /// Virtual folders and shared drives: they cannot be renamed, moved or removed from here.
    pub fixed: bool,
}

fn sanitized(name: &str) -> String {
    name.replace('/', &SLASH_LOOKALIKE.to_string())
}

impl Item {
    pub fn virtual_dir(id: &str, content_id: &str, name: &str) -> Self {
        Self {
            id: id.to_owned(),
            content_id: content_id.to_owned(),
            parent_id: ROOT_ID.to_owned(),
            name: name.to_owned(),
            kind: ItemKind::Folder,
            size: None,
            modified: None,
            created: None,
            fixed: true,
        }
    }

    pub fn from_file(file: DriveFile, listed_in: &str) -> Self {
        let shortcut = file
            .shortcut_details
            .filter(|_| file.mime_type == SHORTCUT_MIME);
        let (content_id, mime) = match &shortcut {
            Some(details) => (details.target_id.clone(), details.target_mime_type.as_str()),
            None => (file.id.clone(), file.mime_type.as_str()),
        };
        let kind = ItemKind::of(mime, shortcut.is_some());
        let name = match kind {
            ItemKind::Export(export) => format!("{}.{}", sanitized(&file.name), export.extension),
            _ => sanitized(&file.name),
        };
        Self {
            parent_id: file
                .parents
                .first()
                .cloned()
                .unwrap_or_else(|| listed_in.to_owned()),
            content_id,
            id: file.id,
            name,
            kind,
            size: file.size.and_then(|size| size.parse().ok()),
            modified: file.modified_time.as_deref().and_then(parse_rfc3339),
            created: file.created_time.as_deref().and_then(parse_rfc3339),
            fixed: false,
        }
    }

    pub fn from_shared_drive(drive: SharedDrive) -> Self {
        Self {
            created: drive.created_time.as_deref().and_then(parse_rfc3339),
            fixed: true,
            parent_id: SHARED_DRIVES_ID.to_owned(),
            ..Self::virtual_dir(&drive.id, &drive.id, &sanitized(&drive.name))
        }
    }

    /// A shortcut to a file knows neither size nor times; the target does.
    pub fn is_file_shortcut(&self) -> bool {
        self.id != self.content_id && !self.kind.is_container()
    }

    /// The Drive name for a display name typed by the user: the export extension is ours, not Drive's.
    pub fn drive_name_for(&self, display: &str) -> String {
        let ItemKind::Export(export) = self.kind else {
            return display.to_owned();
        };
        let suffix = format!(".{}", export.extension);
        display.strip_suffix(&suffix).unwrap_or(display).to_owned()
    }
}

/// Gives clashing names a deterministic suffix: the oldest (then lowest id) keeps the name,
/// the next becomes `name (2)`, and so on. Folders carry the suffix at the end, files before the extension.
pub(super) fn assign_display_names(items: &mut [Item]) {
    items.sort_by(|a, b| a.created.cmp(&b.created).then_with(|| a.id.cmp(&b.id)));
    let mut taken = HashSet::new();
    for item in items {
        item.name = unique_name(&item.name, item.kind.is_container(), &taken);
        taken.insert(item.name.clone());
    }
}

fn unique_name(base: &str, is_folder: bool, taken: &HashSet<String>) -> String {
    let mut candidate = base.to_owned();
    let mut n = 2;
    while taken.contains(&candidate) {
        candidate = with_counter(base, is_folder, n);
        n += 1;
    }
    candidate
}

fn with_counter(name: &str, is_folder: bool, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !is_folder && !stem.is_empty() && ext.len() <= 5 => {
            format!("{stem} ({n}).{ext}")
        }
        _ => format!("{name} ({n})"),
    }
}

/// The part of a path that decides which Drive it lives in; `None` for virtual folders and Shared with me.
/// Server-side copies and moves are only allowed within one scope.
pub(super) fn drive_scope(path: &fx_core::RemotePath) -> Option<String> {
    let mut parts = path.components();
    match parts.next()? {
        MY_DRIVE => Some(MY_DRIVE.to_owned()),
        SHARED_DRIVES => parts.next().map(|drive| format!("{SHARED_DRIVES}/{drive}")),
        _ => None,
    }
}

/// Parses the UTC timestamps Drive reports, like `2024-05-01T12:34:56.789Z`.
pub(super) fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let (date, time) = text.split_once('T')?;
    let time = time.strip_suffix('Z')?;
    let mut date = date.splitn(3, '-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: i64 = date.next()?.parse().ok()?;
    let day: i64 = date.next()?.parse().ok()?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut clock = clock.splitn(3, ':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    let second: i64 = clock.next()?.parse().ok()?;
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    let nanos: u32 = format!("{fraction:0<9}").get(..9)?.parse().ok()?;
    Some(UNIX_EPOCH + Duration::new(u64::try_from(seconds).ok()?, nanos))
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
