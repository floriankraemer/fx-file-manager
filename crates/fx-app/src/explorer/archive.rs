//! Archives in the explorer: what the active folder allows, extracting, compressing and opening
//! files that only exist inside an archive.

use super::{Explorer, open_with_system};
use crate::jobs::Work;
use crate::location::{archive_file_name, archive_folder_name, is_archive_folder};
use crate::ops::{NoticeKind, display_name, unique_name, validate_name};
use crate::remote_paths::is_remote_path;
use crate::tab::LoadState;
use crate::temp::private_temp_dir;
use fx_core::{ArchiveFormat, CreateRequest, EntryKind, ExtractRequest, Level, split_archive_path};
use std::collections::{BTreeMap, HashSet};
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

    /// Whether `folder` is an archive or lies in one. The shown folder's answer is the listing's;
    /// any other costs a check, which touches the disk only below names that look like archives.
    pub(super) fn is_archive_location(&self, folder: &Path) -> bool {
        if is_remote_path(folder) {
            return false;
        }
        match self.active().state() {
            LoadState::Loaded(view) if view.path == folder => view.archive.is_some(),
            _ => is_archive_folder(folder),
        }
    }

    /// The folders of `paths` that are inside archives, asking once per folder.
    pub(super) fn archive_parents(&self, paths: &[PathBuf]) -> HashSet<PathBuf> {
        let parents: HashSet<&Path> = paths.iter().filter_map(|p| p.parent()).collect();
        parents
            .into_iter()
            .filter(|folder| self.is_archive_location(folder))
            .map(Path::to_path_buf)
            .collect()
    }

    /// Whether `path` only exists inside an archive. The archive file itself is an ordinary file.
    pub(super) fn inside_archive(&self, path: &Path) -> bool {
        path.parent()
            .is_some_and(|folder| self.is_archive_location(folder))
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
        if self.refuse_remote_archive(self.active().location().is_remote()) {
            return;
        }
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
        let mut groups: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
        for source in sources {
            let (Some(folder), Some(name)) = (source.parent(), source.file_name()) else {
                continue;
            };
            groups.entry(folder).or_default().push(name.into());
        }
        for (folder, entries) in groups {
            let Some((archive, base)) = split_archive_path(folder) else {
                continue;
            };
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
        self.archive_name_taken_in(self.active().path(), name)
    }

    /// Like [`Explorer::archive_name_taken`] for the folder an archive goes to: another folder than the
    /// shown one is checked on disk.
    pub fn archive_name_taken_in(&self, folder: &Path, name: &str) -> bool {
        if folder != self.active().path() {
            return folder.join(name).symlink_metadata().is_ok();
        }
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
        let sources = self.entry_paths(rows);
        let folder = self.active().path().to_path_buf();
        self.submit_compression(&folder, sources, &name, ArchiveFormat::Zip, Level::Normal);
    }

    /// The folder a tree row's archive goes to: next to it. `None` for a root.
    pub fn archive_folder_of(path: &Path) -> Option<&Path> {
        path.parent().filter(|p| !p.as_os_str().is_empty())
    }

    /// The file name [`Explorer::compress_path_to_zip`] would create, for its menu label.
    pub fn quick_zip_name_of(&self, path: &Path) -> String {
        let folder = Self::archive_folder_of(path).unwrap_or(path);
        let stem = path.file_name().map_or_else(
            || crate::t("archive.default_name").to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let stem = unique_name(&stem, |stem| {
            !self.archive_name_taken_in(folder, &archive_file_name(stem, ArchiveFormat::Zip))
        });
        archive_file_name(&stem, ArchiveFormat::Zip)
    }

    /// Compresses the folder at `path` into a new zip file next to it.
    pub fn compress_path_to_zip(&mut self, path: &Path) {
        let Some(folder) = Self::archive_folder_of(path).map(Path::to_path_buf) else {
            return;
        };
        let name = self.quick_zip_name_of(path);
        self.submit_compression(
            &folder,
            vec![path.to_path_buf()],
            &name,
            ArchiveFormat::Zip,
            Level::Normal,
        );
    }

    fn entry_paths(&self, rows: &[usize]) -> Vec<PathBuf> {
        rows.iter()
            .filter_map(|&row| self.entry_path(row))
            .collect()
    }

    /// Compresses `sources` into `stem` plus the format's extension, in `folder`.
    /// Takes paths, so a dialog keeps to what was chosen even if the listing changed behind it.
    /// An existing file is never replaced.
    pub fn compress(
        &mut self,
        folder: &Path,
        sources: Vec<PathBuf>,
        stem: &str,
        format: ArchiveFormat,
        level: Level,
    ) {
        if let Err(err) = validate_name(stem) {
            return self.notify(NoticeKind::Error, err.to_string());
        }
        let name = archive_file_name(stem, format);
        if self.archive_name_taken_in(folder, &name) {
            let text = crate::tr("notice.exists", &[("name", &name)]);
            return self.notify(NoticeKind::Error, text);
        }
        self.submit_compression(folder, sources, &name, format, level);
    }

    fn submit_compression(
        &mut self,
        folder: &Path,
        sources: Vec<PathBuf>,
        name: &str,
        format: ArchiveFormat,
        level: Level,
    ) {
        let remote = is_remote_path(folder) || sources.iter().any(|path| is_remote_path(path));
        if self.refuse_remote_archive(remote) {
            return;
        }
        if self.refuse_read_only(self.is_archive_location(folder)) {
            return;
        }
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
        if self.refuse_remote_open(is_remote_path(&path)) {
            return;
        }
        if self.inside_archive(&path) {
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

    /// For a UI that would otherwise open a dialog or a search bar before anything could refuse.
    pub fn explain_read_only(&mut self) {
        self.refuse_read_only(true);
    }

    pub fn explain_unavailable_in_archive(&mut self) {
        self.refuse_unavailable(true);
    }

    /// Shows why a change is refused when it would touch the inside of an archive.
    pub(super) fn refuse_read_only(&mut self, in_archive: bool) -> bool {
        if in_archive {
            self.notify(NoticeKind::Error, crate::t("notice.archive_read_only"));
        }
        in_archive
    }

    /// Archives are neither read nor written on a server yet.
    pub(super) fn refuse_remote_archive(&mut self, remote: bool) -> bool {
        if remote {
            self.notify(NoticeKind::Error, crate::t("error.remote_archive"));
        }
        remote
    }

    /// A file on a server has no local copy to hand to a program.
    pub(super) fn refuse_remote_open(&mut self, remote: bool) -> bool {
        if remote {
            self.notify(NoticeKind::Error, crate::t("notice.remote_open"));
        }
        remote
    }

    /// Shows why something that needs a real file does nothing for `path`.
    pub(super) fn refuse_unavailable(&mut self, in_archive: bool) -> bool {
        if in_archive {
            self.notify(NoticeKind::Error, crate::t("notice.archive_unavailable"));
        }
        in_archive
    }
}
