//! Archives in the explorer: what the active folder allows, extracting, compressing and opening
//! files that only exist inside an archive.

use super::{Explorer, open_with_system};
use crate::jobs::{Work, private_temp_dir};
use crate::location::{archive_file_name, archive_folder_name, inside_archive, is_archive_folder};
use crate::ops::{NoticeKind, display_name, unique_name, validate_name};
use crate::tab::LoadState;
use fx_core::{ArchiveFormat, CreateRequest, EntryKind, ExtractRequest, Level, split_archive_path};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub(super) type SystemOpen = fn(&Path) -> std::io::Result<()>;
pub(super) const SYSTEM_OPEN: SystemOpen = open_with_system;

impl Explorer {
    /// The archive file the active tab is browsing. Cheap enough to ask every frame; `None` until
    /// the folder has loaded.
    pub fn active_archive(&self) -> Option<&Path> {
        match self.active().state() {
            LoadState::Loaded(view) => view.archive.as_deref(),
            LoadState::Loading | LoadState::Failed(_) => None,
        }
    }

    /// Whether `row` is a file that opens as an archive. Judged by the listing and the name alone.
    pub fn is_archive_row(&self, row: usize) -> bool {
        let is_file = matches!(
            self.entry_kind(row),
            Some(EntryKind::File | EntryKind::Symlink)
        );
        let name = self.active().name_at(row);
        is_file && name.is_some_and(|n| ArchiveFormat::from_path(Path::new(n)).is_some())
    }

    /// Inside an archive: extracts the entries at `rows` (none: the whole archive) next to the
    /// archive. Elsewhere: extracts each archive file among `rows` into the shown folder.
    pub fn extract_here(&mut self, rows: &[usize]) {
        self.extract_rows(rows, false);
    }

    /// Like [`Explorer::extract_here`], into a new folder named after the archive.
    pub fn extract_to_folder(&mut self, rows: &[usize]) {
        self.extract_rows(rows, true);
    }

    fn extract_rows(&mut self, rows: &[usize], to_folder: bool) {
        let mut requests = match self.active_archive() {
            Some(archive) => self.member_request(archive, rows).into_iter().collect(),
            None => self.archive_file_requests(rows),
        };
        if requests.is_empty() {
            return self.notify(NoticeKind::Error, crate::t("notice.nothing_selected"));
        }
        for req in &mut requests {
            req.folder = to_folder.then(|| archive_folder_name(&req.archive));
        }
        for req in requests {
            self.submit_extraction(req);
        }
        self.poll_transfers();
    }

    fn member_request(&self, archive: &Path, rows: &[usize]) -> Option<ExtractRequest> {
        let entries: Vec<PathBuf> = rows
            .iter()
            .filter_map(|&row| self.active().name_at(row).map(PathBuf::from))
            .collect();
        // Rows that name nothing must not widen into "the whole archive".
        if entries.is_empty() && !rows.is_empty() {
            return None;
        }
        let base = if entries.is_empty() {
            Path::new("")
        } else {
            self.active().path().strip_prefix(archive).ok()?
        };
        let dest = archive.parent()?;
        Some(self.extraction(archive, base, entries, dest))
    }

    fn archive_file_requests(&self, rows: &[usize]) -> Vec<ExtractRequest> {
        let dest = self.active().path();
        rows.iter()
            .filter(|&&row| self.is_archive_row(row))
            .filter_map(|&row| self.entry_path(row))
            .map(|archive| self.extraction(&archive, Path::new(""), Vec::new(), dest))
            .collect()
    }

    fn extraction(
        &self,
        archive: &Path,
        base: &Path,
        entries: Vec<PathBuf>,
        dest: &Path,
    ) -> ExtractRequest {
        ExtractRequest {
            archive: archive.to_path_buf(),
            base: base.to_path_buf(),
            entries,
            dest: dest.to_path_buf(),
            folder: None,
            limits: self.settings.archive.limits(),
        }
    }

    fn submit_extraction(&mut self, req: ExtractRequest) {
        let dest = match &req.folder {
            Some(folder) => folder.to_string_lossy().into_owned(),
            None => display_name(&req.dest),
        };
        let name = display_name(&req.archive);
        let label = crate::tr("transfer.extracting", &[("name", &name), ("dest", &dest)]);
        self.transfers.submit(Work::Extract(req), label);
    }

    /// Copies entries that live in archives into the real folder `dest`: one extraction per folder
    /// they come from.
    pub(super) fn extract_into(&mut self, sources: &[PathBuf], dest: &Path) {
        let mut groups: BTreeMap<(PathBuf, PathBuf), Vec<PathBuf>> = BTreeMap::new();
        for (archive, inner) in sources.iter().filter_map(|s| split_archive_path(s)) {
            let (Some(base), Some(name)) = (inner.parent(), inner.file_name()) else {
                continue;
            };
            let group = groups.entry((archive, base.to_path_buf())).or_default();
            group.push(name.into());
        }
        for ((archive, base), entries) in groups {
            let req = self.extraction(&archive, &base, entries, dest);
            self.submit_extraction(req);
        }
    }

    /// The name, without extension, proposed for an archive of `rows`: the single entry's, else the
    /// shown folder's.
    pub fn default_archive_stem(&self, rows: &[usize]) -> String {
        let single = match rows {
            [row] => self.entry_stem(*row),
            _ => None,
        };
        let name = single.or_else(|| self.active().path().file_name().map(OsString::from));
        name.map_or_else(
            || crate::t("archive.default_name").to_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    fn entry_stem(&self, row: usize) -> Option<OsString> {
        let name = Path::new(self.active().name_at(row)?);
        let stem = match self.entry_kind(row) {
            Some(EntryKind::Dir) => name.as_os_str(),
            _ => name.file_stem()?,
        };
        Some(stem.to_os_string())
    }

    /// Whether the shown listing already has an entry called `name`. Reads the listing only, so a
    /// dialog may ask every frame; the job itself never overwrites.
    // ponytail: linear scan, ASCII-only case folding; index the names if huge folders make dialogs lag
    pub fn archive_name_taken(&self, name: &str) -> bool {
        let LoadState::Loaded(view) = self.active().state() else {
            return false;
        };
        let listing = &view.listing;
        let ignore_case = cfg!(any(windows, target_os = "macos"));
        listing.entries.iter().any(|entry| {
            let taken = listing.name(entry);
            taken == name || (ignore_case && taken.eq_ignore_ascii_case(name))
        })
    }

    /// The file name [`Explorer::compress_to_zip`] would create, for its menu label.
    pub fn quick_zip_name(&self, rows: &[usize]) -> String {
        let stem = unique_name(&self.default_archive_stem(rows), |stem| {
            !self.archive_name_taken(&archive_file_name(stem, ArchiveFormat::Zip))
        });
        archive_file_name(&stem, ArchiveFormat::Zip)
    }

    /// Compresses the entries at `rows` into a new zip file in the shown folder.
    pub fn compress_to_zip(&mut self, rows: &[usize]) {
        let name = self.quick_zip_name(rows);
        self.submit_compression(rows, &name, ArchiveFormat::Zip, Level::Normal);
    }

    /// Compresses the entries at `rows` into `stem` plus the format's extension, in the shown folder.
    /// An existing file is never replaced.
    pub fn compress(&mut self, rows: &[usize], stem: &str, format: ArchiveFormat, level: Level) {
        if let Err(err) = validate_name(stem) {
            return self.notify(NoticeKind::Error, err.to_string());
        }
        let name = archive_file_name(stem, format);
        if self.archive_name_taken(&name) {
            let text = crate::tr("notice.exists", &[("name", &name)]);
            return self.notify(NoticeKind::Error, text);
        }
        self.submit_compression(rows, &name, format, level);
    }

    fn submit_compression(
        &mut self,
        rows: &[usize],
        name: &str,
        format: ArchiveFormat,
        level: Level,
    ) {
        let folder = self.active().path().to_path_buf();
        if self.refuse_read_only(is_archive_folder(&folder)) {
            return;
        }
        let sources: Vec<PathBuf> = rows
            .iter()
            .filter_map(|&row| self.entry_path(row))
            .collect();
        if sources.is_empty() {
            return self.notify(NoticeKind::Error, crate::t("notice.nothing_selected"));
        }
        let count = sources.len() as u64;
        let label = crate::tn("transfer.compressing", count, &[("name", name)]);
        let req = CreateRequest {
            sources,
            archive: folder.join(name),
            format,
            level,
        };
        self.transfers.submit(Work::Compress(req), label);
        self.poll_transfers();
    }

    /// Hands the file at `row` to the system's application, also when it is an archive.
    pub fn open_in_system(&mut self, row: usize) {
        let Some(path) = self.entry_path(row) else {
            return;
        };
        if inside_archive(&path) {
            return self.open_member(&path);
        }
        self.open_with_handler(&path);
    }

    pub(super) fn open_with_handler(&mut self, path: &Path) {
        let Err(err) = (self.system_open)(path) else {
            return;
        };
        log::warn!("cannot open {}: {err}", path.display());
        self.notify_open_failed(path, &err);
    }

    /// Extracts the file at the virtual `path` into a private folder, then opens that copy.
    pub(super) fn open_member(&mut self, path: &Path) {
        let Some((archive, inner)) = split_archive_path(path) else {
            return;
        };
        let (Some(base), Some(name)) = (inner.parent(), inner.file_name()) else {
            return;
        };
        let folder = match private_temp_dir() {
            Ok(folder) => folder,
            Err(err) => return self.notify_open_failed(path, &err),
        };
        let req = self.extraction(&archive, base, vec![name.into()], &folder);
        let label = crate::tr("transfer.opening", &[("name", &display_name(path))]);
        self.transfers.submit(Work::Open(req), label);
        self.poll_transfers();
    }

    fn notify_open_failed(&mut self, path: &Path, err: &std::io::Error) {
        let args = [("name", display_name(path)), ("error", err.to_string())];
        let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
        self.notify_error(crate::tr("notice.open_failed", &args));
    }

    /// Shows why a change is refused when it would touch the inside of an archive.
    pub(super) fn refuse_read_only(&mut self, in_archive: bool) -> bool {
        if in_archive {
            self.notify(NoticeKind::Error, crate::t("notice.archive_read_only"));
        }
        in_archive
    }

    /// Shows why something that needs a real file does nothing for `path`.
    pub(super) fn refuse_unavailable(&mut self, in_archive: bool) -> bool {
        if in_archive {
            self.notify(NoticeKind::Error, crate::t("notice.archive_unavailable"));
        }
        in_archive
    }
}
