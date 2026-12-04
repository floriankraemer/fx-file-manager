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

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::RemotePath;

    fn file(json: &str) -> Item {
        let file: DriveFile = serde_json::from_str(json).unwrap();
        Item::from_file(file, "listed")
    }

    fn path(text: &str) -> RemotePath {
        RemotePath::new(text).unwrap()
    }

    fn secs(time: Option<SystemTime>) -> Option<u64> {
        time.map(|t| t.duration_since(UNIX_EPOCH).unwrap().as_secs())
    }

    #[test]
    fn rfc3339_timestamps_keep_their_fraction() {
        let time = parse_rfc3339("2024-05-01T12:34:56.789Z").unwrap();
        assert_eq!(time, UNIX_EPOCH + Duration::new(1_714_566_896, 789_000_000));
        assert_eq!(secs(parse_rfc3339("1970-01-01T00:00:00Z")), Some(0));
        assert_eq!(
            secs(parse_rfc3339("2024-02-29T00:00:00.5Z")),
            Some(1_709_164_800)
        );
    }

    #[test]
    fn malformed_timestamps_are_none() {
        for text in [
            "",
            "2024-05-01",
            "2024-05-01T12:34:56",
            "2024-05-01T12:34Z",
            "x-y-zT00:00:00Z",
            "1969-12-31T23:59:59Z",
        ] {
            assert_eq!(parse_rfc3339(text), None, "{text:?}");
        }
    }

    #[test]
    fn plain_files_and_folders() {
        let doc = file(
            r#"{"id":"1","name":"a.txt","mimeType":"text/plain","size":"12","modifiedTime":"2024-05-01T00:00:00Z","parents":["p"]}"#,
        );
        assert_eq!(
            (
                doc.kind,
                doc.size,
                doc.parent_id.as_str(),
                doc.name.as_str()
            ),
            (ItemKind::File, Some(12), "p", "a.txt")
        );
        assert_eq!(doc.kind.entry_kind(), EntryKind::File);
        let folder = file(&format!(
            r#"{{"id":"2","name":"d","mimeType":"{FOLDER_MIME}"}}"#
        ));
        assert_eq!(
            (folder.kind, folder.parent_id.as_str()),
            (ItemKind::Folder, "listed")
        );
        assert!(folder.kind.is_container());
        assert_eq!(folder.kind.entry_kind(), EntryKind::Dir);
    }

    #[test]
    fn slashes_in_names_are_replaced_by_a_lookalike() {
        let item = file(r#"{"id":"1","name":"a/b","mimeType":"text/plain"}"#);
        assert_eq!(item.name, "a\u{2215}b");
    }

    #[test]
    fn google_documents_are_exported_with_an_extension() {
        let doc =
            file(r#"{"id":"1","name":"Plan","mimeType":"application/vnd.google-apps.document"}"#);
        assert_eq!(doc.name, "Plan.docx");
        assert!(matches!(
            doc.kind,
            ItemKind::Export(Export {
                extension: "docx",
                ..
            })
        ));
        assert_eq!(doc.kind.entry_kind(), EntryKind::File);
        assert_eq!(doc.drive_name_for("Renamed.docx"), "Renamed");
        assert_eq!(doc.drive_name_for("Renamed"), "Renamed");
        for (mime, extension) in [
            ("spreadsheet", "xlsx"),
            ("presentation", "pptx"),
            ("drawing", "png"),
        ] {
            let item = file(&format!(
                r#"{{"id":"1","name":"n","mimeType":"application/vnd.google-apps.{mime}"}}"#
            ));
            assert_eq!(item.name, format!("n.{extension}"));
        }
    }

    #[test]
    fn other_native_types_are_opaque() {
        let form =
            file(r#"{"id":"1","name":"Survey","mimeType":"application/vnd.google-apps.form"}"#);
        assert_eq!(
            (form.kind, form.name.as_str()),
            (ItemKind::Opaque, "Survey")
        );
        assert_eq!(form.kind.entry_kind(), EntryKind::Other);
    }

    #[test]
    fn a_name_is_only_stripped_for_exports() {
        let plain = file(r#"{"id":"1","name":"a.docx","mimeType":"application/octet-stream"}"#);
        assert_eq!(plain.drive_name_for("b.docx"), "b.docx");
    }

    #[test]
    fn shortcuts_read_through_to_their_target() {
        let to_folder = file(&format!(
            r#"{{"id":"s","name":"link","mimeType":"{SHORTCUT_MIME}","shortcutDetails":{{"targetId":"t","targetMimeType":"{FOLDER_MIME}"}}}}"#
        ));
        assert_eq!(
            (
                to_folder.kind,
                to_folder.id.as_str(),
                to_folder.content_id.as_str()
            ),
            (ItemKind::FolderShortcut, "s", "t")
        );
        assert_eq!(to_folder.kind.entry_kind(), EntryKind::Symlink);
        assert!(!to_folder.is_file_shortcut());
        let to_file = file(&format!(
            r#"{{"id":"s","name":"link","mimeType":"{SHORTCUT_MIME}","shortcutDetails":{{"targetId":"t","targetMimeType":"text/plain"}}}}"#
        ));
        assert_eq!(to_file.kind, ItemKind::File);
        assert!(to_file.is_file_shortcut());
    }

    #[test]
    fn shortcut_mime_without_details_is_a_plain_file() {
        let item = file(&format!(
            r#"{{"id":"s","name":"link","mimeType":"{SHORTCUT_MIME}"}}"#
        ));
        assert_eq!(item.kind, ItemKind::Opaque);
    }

    #[test]
    fn virtual_folders_and_shared_drives_are_fixed() {
        let virt = Item::virtual_dir(ROOT_ID, "x", "n");
        assert!(virt.fixed && virt.kind.is_container());
        let drive: SharedDrive = serde_json::from_str(
            r#"{"id":"d1","name":"Team/Docs","createdTime":"2024-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        let item = Item::from_shared_drive(drive);
        assert_eq!(
            (
                item.id.as_str(),
                item.name.as_str(),
                item.parent_id.as_str()
            ),
            ("d1", "Team\u{2215}Docs", SHARED_DRIVES_ID)
        );
        assert!(item.fixed && item.created.is_some());
    }

    fn named(id: &str, name: &str, created: &str, folder: bool) -> Item {
        let mime = if folder { FOLDER_MIME } else { "text/plain" };
        file(&format!(
            r#"{{"id":"{id}","name":"{name}","mimeType":"{mime}","createdTime":"{created}"}}"#
        ))
    }

    #[test]
    fn clashing_names_get_counters_oldest_first() {
        let mut items = vec![
            named("b", "a.txt", "2024-01-02T00:00:00Z", false),
            named("a", "a.txt", "2024-01-01T00:00:00Z", false),
            named("c", "a.txt", "2024-01-03T00:00:00Z", false),
        ];
        assign_display_names(&mut items);
        let names: Vec<(&str, &str)> = items
            .iter()
            .map(|i| (i.id.as_str(), i.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [("a", "a.txt"), ("b", "a (2).txt"), ("c", "a (3).txt")]
        );
    }

    #[test]
    fn equal_creation_times_fall_back_to_the_id() {
        let mut items = vec![
            named("z", "x", "2024-01-01T00:00:00Z", true),
            named("m", "x", "2024-01-01T00:00:00Z", true),
        ];
        assign_display_names(&mut items);
        let names: Vec<(&str, &str)> = items
            .iter()
            .map(|i| (i.id.as_str(), i.name.as_str()))
            .collect();
        assert_eq!(names, [("m", "x"), ("z", "x (2)")]);
    }

    #[test]
    fn folders_and_dotless_names_take_the_counter_at_the_end() {
        let mut items = vec![
            named("1", "v1.2", "2024-01-01T00:00:00Z", true),
            named("2", "v1.2", "2024-01-02T00:00:00Z", true),
            named("3", ".env", "2024-01-03T00:00:00Z", false),
            named("4", ".env", "2024-01-04T00:00:00Z", false),
            named("5", "a.longext", "2024-01-05T00:00:00Z", false),
            named("6", "a.longext", "2024-01-06T00:00:00Z", false),
        ];
        assign_display_names(&mut items);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "v1.2",
                "v1.2 (2)",
                ".env",
                ".env (2)",
                "a.longext",
                "a.longext (2)"
            ]
        );
    }

    #[test]
    fn a_counter_never_collides_with_an_existing_name() {
        let mut items = vec![
            named("1", "a", "2024-01-01T00:00:00Z", true),
            named("2", "a (2)", "2024-01-02T00:00:00Z", true),
            named("3", "a", "2024-01-03T00:00:00Z", true),
        ];
        assign_display_names(&mut items);
        let mut names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn copies_and_moves_stay_within_one_drive() {
        assert_eq!(
            drive_scope(&path("/My Drive/a/b")).as_deref(),
            Some("My Drive")
        );
        assert_eq!(drive_scope(&path("/My Drive")).as_deref(), Some("My Drive"));
        assert_eq!(
            drive_scope(&path("/Shared drives/Team/x")).as_deref(),
            Some("Shared drives/Team")
        );
        assert_eq!(drive_scope(&path("/Shared drives")), None);
        assert_eq!(drive_scope(&path("/Shared with me/x")), None);
        assert_eq!(drive_scope(&RemotePath::root()), None);
    }

    #[test]
    fn list_responses_parse_with_defaults() {
        let list: FileList = serde_json::from_str(r#"{"nextPageToken":"t"}"#).unwrap();
        assert_eq!(
            (list.next_page_token.as_deref(), list.files.len()),
            (Some("t"), 0)
        );
        let drives: DriveList =
            serde_json::from_str(r#"{"drives":[{"id":"d","name":"n"}]}"#).unwrap();
        assert_eq!((drives.next_page_token, drives.drives.len()), (None, 1));
    }
}
