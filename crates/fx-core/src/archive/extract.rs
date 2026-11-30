//! Extraction. Per-entry problems are recorded and skipped; limits, cancel and a broken archive
//! end the job.

use super::destination::{Attributes, Destination};
use super::format::Format;
use super::job;
use super::meter::{self, Limits};
use super::names::{is_selected, safe_join};
use super::origin::Origin;
use super::source::{self, RawEntry};
use super::tar_stream::{self, Stream};
use crate::copy::progress::{ErrorOp, Progress};
use crate::copy::{Item, Shared, Transfer};
use crate::listing::EntryKind;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

const CHUNK: usize = 128 * 1024;
/// Left free on the destination.
const FREE_MARGIN: u64 = 100 << 20;

#[derive(Clone, Debug)]
pub struct ExtractRequest {
    pub archive: PathBuf,
    /// Folder inside the archive that output paths are relative to; empty for its root.
    pub base: PathBuf,
    /// Entries to extract, relative to `base`; empty for everything below it.
    pub entries: Vec<PathBuf>,
    /// An existing folder.
    pub dest: PathBuf,
    /// Extract into a new folder of this name inside `dest`.
    pub folder: Option<OsString>,
    pub limits: Limits,
}

/// Extracts on a thread of its own. Existing names are never touched: the new one gets "(2)".
pub fn extract(req: ExtractRequest, notify: impl Fn() + Send + Sync + 'static) -> Transfer {
    let count = req.entries.len().max(1);
    let item = Item {
        src: req.archive.clone(),
        dst: req.dest.clone(),
    };
    job::spawn(vec![item; count], notify, move |shared| run(&req, shared))
}

fn run(req: &ExtractRequest, shared: &Arc<Shared>) -> bool {
    let free = crate::sys::copy::free_space(&req.dest);
    let result = Extraction::new(req, shared, free).and_then(|mut x| x.run());
    let Err(e) = result else {
        return true;
    };
    if !shared.is_cancelled() {
        log::warn!("extracting {} failed: {e}", req.archive.display());
        shared.record(&req.archive, ErrorOp::Preflight, &e, false);
    }
    false
}

/// The byte budget and what to blame when it runs out.
#[derive(Clone, Copy)]
struct Budget {
    max: u64,
    reason: &'static str,
}

impl Budget {
    fn new(limits: &Limits, free: Option<u64>) -> Self {
        let free = free.map(|f| f.saturating_sub(FREE_MARGIN));
        match free.filter(|&f| f < limits.max_total_bytes) {
            Some(max) => Self {
                max,
                reason: "free space at the destination",
            },
            None => Self {
                max: limits.max_total_bytes,
                reason: "max_total_gib",
            },
        }
    }

    fn check(self, total: u64) -> io::Result<()> {
        if total <= self.max {
            return Ok(());
        }
        Err(meter::limit(format!(
            "more than {} bytes of content ({})",
            self.max, self.reason
        )))
    }
}

struct Extraction<'a> {
    req: &'a ExtractRequest,
    shared: &'a Arc<Shared>,
    dest: Destination,
    budget: Budget,
    written: u64,
    /// Size of the archive file: what a tar's output is measured against.
    archive_len: u64,
    origin: Origin,
    selected: HashSet<&'a Path>,
    found: HashSet<PathBuf>,
}

/// A cut-off tar just ends: without this check it would leave a shortened file behind.
fn complete(written: u64, declared: u64) -> io::Result<()> {
    if written < declared {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

impl<'a> Extraction<'a> {
    fn new(
        req: &'a ExtractRequest,
        shared: &'a Arc<Shared>,
        free: Option<u64>,
    ) -> io::Result<Self> {
        let folder = req.folder.as_deref();
        if folder.is_some_and(|f| Path::new(f).file_name() != Some(f)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            req,
            shared,
            dest: Destination::new(&req.dest, folder)?.limit_folders(req.limits.max_entries),
            budget: Budget::new(&req.limits, free),
            written: 0,
            archive_len: fs::metadata(&req.archive).map_or(0, |m| m.len()),
            origin: Origin::of(&req.archive),
            selected: req.entries.iter().map(PathBuf::as_path).collect(),
            found: HashSet::new(),
        })
    }

    fn run(&mut self) -> io::Result<()> {
        let result = self.shared.checkpoint().and_then(|()| self.unpack());
        if result.as_ref().is_err_and(meter::is_limit) {
            self.dest.discard();
            return result;
        }
        for (path, e) in self.dest.finish() {
            self.shared.record(&path, ErrorOp::Metadata, &e, true);
        }
        result?;
        self.report_missing();
        Ok(())
    }

    fn unpack(&mut self) -> io::Result<()> {
        let format = Format::from_path(&self.req.archive).ok_or(io::ErrorKind::Unsupported)?;
        match format {
            Format::Zip => self.unzip(),
            _ => self.untar(format),
        }
    }

    fn report_missing(&self) {
        let missing = self.selected.iter().filter(|s| !self.found.contains(**s));
        for entry in missing {
            let path = self.req.archive.join(&self.req.base).join(entry);
            let e = io::Error::new(io::ErrorKind::NotFound, "no such entry in the archive");
            self.shared.record(&path, ErrorOp::Copy, &e, false);
        }
    }

    fn check_count(&self, entries: u64) -> io::Result<()> {
        let max = self.req.limits.max_entries;
        if entries <= max {
            return Ok(());
        }
        Err(meter::limit(format!(
            "more than {max} entries (max_entries)"
        )))
    }

    /// The output path of `entry`, if it is selected and safe to write.
    fn target(&mut self, entry: &RawEntry) -> Option<PathBuf> {
        if entry.is_root() || !is_selected(&entry.name, &self.req.base, &self.selected) {
            return None;
        }
        let safe = match safe_join(&entry.name) {
            Ok(safe) => safe,
            Err(why) => {
                self.skip(entry, why, false);
                return None;
            }
        };
        let rel = safe.strip_prefix(&self.req.base).ok()?;
        if rel.as_os_str().is_empty() {
            return None;
        }
        if self.selected.is_empty() {
            return Some(rel.to_path_buf());
        }
        let hit = rel.ancestors().find(|a| self.selected.contains(a))?;
        self.found.insert(hit.to_path_buf());
        Some(rel.to_path_buf())
    }

    fn entry_path(&self, entry: &RawEntry) -> PathBuf {
        let name = String::from_utf8_lossy(&entry.name);
        self.req.archive.join(name.trim_start_matches(['/', '\\']))
    }

    fn skip(&self, entry: &RawEntry, why: &str, warning: bool) {
        Progress::add(&self.shared.progress.skipped, 1);
        let e = io::Error::new(io::ErrorKind::Unsupported, why);
        let path = self.entry_path(entry);
        self.shared.record(&path, ErrorOp::Unsupported, &e, warning);
    }

    fn fail(&self, entry: &RawEntry, op: ErrorOp, e: &io::Error) {
        self.shared.record(&self.entry_path(entry), op, e, false);
    }

    /// Writes one entry; an error is one of its content, after the partial file was removed.
    fn write_entry(
        &mut self,
        entry: &RawEntry,
        rel: &Path,
        content: &mut dyn Read,
        compressed: Option<u64>,
    ) -> io::Result<()> {
        let attributes = Attributes {
            mtime: entry.mtime,
            mode: entry.mode,
        };
        match entry.kind {
            EntryKind::File => {}
            EntryKind::Dir => {
                let added = self.dest.add_dir(rel, attributes);
                return self.or_report(entry, ErrorOp::CreateDir, added);
            }
            EntryKind::Symlink => {
                self.skip(entry, "symbolic links are not extracted", true);
                return Ok(());
            }
            EntryKind::Other => {
                self.skip(entry, "links and special files are not extracted", true);
                return Ok(());
            }
        }
        let (mut file, path) = match self.dest.create_file(rel) {
            Ok(created) => created,
            Err(e) => return self.or_report(entry, ErrorOp::Copy, Err(e)),
        };
        self.shared.progress.set_current(&path, entry.size);
        let copied = self
            .pump(content, &mut file, compressed)
            .and_then(|n| complete(n, entry.size));
        if let Err(e) = copied {
            drop(file);
            if let Err(remove) = fs::remove_file(&path) {
                self.fail(entry, ErrorOp::Remove, &remove);
            }
            return Err(e);
        }
        // Before the mode and time: the mark needs write access and touches the file.
        if let Err(e) = self.origin.mark(&path) {
            self.shared.record(&path, ErrorOp::Metadata, &e, true);
        }
        if let Err(e) = attributes.apply_to_file(&file, &path) {
            self.shared.record(&path, ErrorOp::Metadata, &e, true);
        }
        Progress::add(&self.shared.progress.files_done, 1);
        Ok(())
    }

    /// Records a failure of one entry; a limit still ends the job.
    fn or_report(&self, entry: &RawEntry, op: ErrorOp, result: io::Result<()>) -> io::Result<()> {
        match result {
            Err(e) if meter::is_limit(&e) => Err(e),
            Err(e) => {
                self.fail(entry, op, &e);
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Limits count the bytes actually written: declared sizes are not trusted.
    fn pump(
        &mut self,
        from: &mut dyn Read,
        to: &mut File,
        compressed: Option<u64>,
    ) -> io::Result<u64> {
        let mut buf = vec![0; CHUNK];
        let mut size = 0;
        loop {
            self.shared.checkpoint()?;
            let n = from.read(&mut buf)?;
            if n == 0 {
                return Ok(size);
            }
            size += n as u64;
            self.written += n as u64;
            self.budget.check(self.written)?;
            // Zip entries compress on their own; a tar (sparse files too) is measured as a whole.
            let (output, input) = match compressed {
                Some(compressed) => (size, compressed),
                None => (self.written, self.archive_len),
            };
            meter::check_ratio(output, input, &self.req.limits)?;
            to.write_all(&buf[..n])?;
            Progress::add(&self.shared.progress.bytes_done, n as u64);
        }
    }

    fn count_total(&self, entry: &RawEntry) {
        if entry.kind != EntryKind::File {
            return;
        }
        Progress::add(&self.shared.progress.files_total, 1);
        Progress::add(&self.shared.progress.bytes_total, entry.size);
    }

    fn unzip(&mut self) -> io::Result<()> {
        let bad = |e: zip::result::ZipError| source::invalid(Format::Zip, e);
        let mut zip = source::open_zip(&self.req.archive)?;
        self.check_count(zip.len() as u64)?;
        let mut work = Vec::new();
        for i in 0..zip.len() {
            let data = zip.by_index_data(i).map_err(bad)?;
            let (entry, compressed) = (source::zip_entry(&data), data.compressed_size());
            let encrypted = data.encrypted();
            let Some(rel) = self.target(&entry) else {
                continue;
            };
            if encrypted {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "encrypted archives are not supported",
                ));
            }
            self.count_total(&entry);
            work.push((i, entry, rel, compressed));
        }
        self.shared
            .progress
            .walk_complete
            .store(true, Ordering::Release);
        for (i, mut entry, rel, compressed) in work {
            self.shared.checkpoint()?;
            let result = zip
                .by_index(i)
                .map_err(io::Error::from)
                .and_then(|mut content| {
                    entry.mtime = source::exact_zip_mtime(&content).or(entry.mtime);
                    self.write_entry(&entry, &rel, &mut content, Some(compressed))
                });
            self.keep_going(&entry, result)?;
        }
        Ok(())
    }

    /// Limits, cancel and a full disk end the job rather than just one entry.
    fn ends_job(&self, e: &io::Error) -> bool {
        meter::is_limit(e) || self.shared.is_cancelled() || e.kind() == io::ErrorKind::StorageFull
    }

    /// Zip entries are independent of each other.
    fn keep_going(&self, entry: &RawEntry, result: io::Result<()>) -> io::Result<()> {
        match result {
            Err(e) if !self.ends_job(&e) => {
                self.fail(entry, ErrorOp::Copy, &e);
                Ok(())
            }
            result => result,
        }
    }

    /// One pass over the stream, whatever is selected.
    fn untar(&mut self, format: Format) -> io::Result<()> {
        let file = File::open(&self.req.archive)?;
        let limits = self.req.limits;
        // Skipped content is not capped: the budget counts what is written.
        let stream = tar_stream::open(format, file, self.shared, limits, u64::MAX)?;
        let tripped = Rc::clone(&stream.tripped);
        self.read_tar(stream).map_err(|e| match tripped.get() {
            Some(trip) => trip.error(&limits),
            None if self.ends_job(&e) => e,
            None => source::invalid(format, e),
        })
    }

    fn read_tar(&mut self, mut stream: Stream) -> io::Result<()> {
        let mut count = 0;
        for item in stream.tar.entries()? {
            let mut content = item?;
            stream.allowance.entry(&content);
            if tar_stream::is_metadata(&content) {
                continue;
            }
            count += 1;
            self.check_count(count)?;
            let entry = source::tar_entry(&content);
            let Some(rel) = self.target(&entry) else {
                continue;
            };
            self.count_total(&entry);
            self.write_entry(&entry, &rel, &mut content, None)?;
        }
        self.shared
            .progress
            .walk_complete
            .store(true, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cancels the job once the first chunk has been handed out.
    struct CancelAfterFirstChunk(Arc<Shared>);

    impl Read for CancelAfterFirstChunk {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.cancel();
            Ok(buf.len())
        }
    }

    fn request(dest: &Path) -> ExtractRequest {
        ExtractRequest {
            archive: dest.join("a.zip"),
            base: PathBuf::new(),
            entries: Vec::new(),
            dest: dest.to_path_buf(),
            folder: None,
            limits: Limits::default(),
        }
    }

    #[test]
    fn cancel_removes_the_partial_entry() {
        let t = tempfile::tempdir().unwrap();
        let req = request(t.path());
        let shared = Arc::new(Shared::new(Box::new(|| {})));
        let mut extraction = Extraction::new(&req, &shared, None).unwrap();
        let entry = RawEntry {
            name: b"big".to_vec(),
            kind: EntryKind::File,
            size: 1 << 30,
            mtime: None,
            mode: None,
        };
        let mut content = CancelAfterFirstChunk(Arc::clone(&shared));
        let result = extraction.write_entry(&entry, Path::new("big"), &mut content, None);
        assert!(result.is_err());
        assert!(!t.path().join("big").exists());
    }

    #[test]
    fn a_cancelled_job_writes_nothing_and_reports_no_error() {
        let t = tempfile::tempdir().unwrap();
        let shared = Arc::new(Shared::new(Box::new(|| {})));
        shared.cancel();
        assert!(!run(&request(t.path()), &shared));
        assert!(shared.report().is_empty());
    }

    #[test]
    fn free_space_caps_the_budget_and_is_named() {
        let limits = Limits {
            max_total_bytes: 10 << 30,
            ..Limits::default()
        };
        for (free, max, reason) in [
            (None, 10 << 30, "max_total_gib"),
            (Some(1 << 40), 10 << 30, "max_total_gib"),
            (Some(FREE_MARGIN + 5), 5, "free space"),
            (Some(1), 0, "free space"),
        ] {
            let budget = Budget::new(&limits, free);
            assert_eq!(budget.max, max);
            assert!(budget.check(max).is_ok());
            let err = budget.check(max + 1).unwrap_err();
            assert!(err.to_string().contains(reason), "{err}");
        }
    }
}
