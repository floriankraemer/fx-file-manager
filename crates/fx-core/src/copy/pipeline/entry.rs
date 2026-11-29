//! Copying one non-directory entry: retries, hardlink groups, verification and progress.

use super::conflicts::Placed;
use super::dirs::Entry;
use super::errors::{At, Failure, is_disk_full, is_transient};
use super::links::{Claim, LinkLeader};
use super::{ItemState, Job, os};
use crate::EntryKind;
use crate::copy::Meta;
use crate::copy::progress::{DiskFull, ErrorOp, Progress, is_cancelled};
use crate::copy::verify;
use std::cell::Cell;
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::time::Duration;

/// Transient network errors restart the file after these pauses.
const RETRY_BACKOFF: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_secs(1),
    Duration::from_secs(4),
];

/// A source file opened (and read) ahead of its copy.
pub(super) type Prefetched = (os::Src, Vec<u8>);

enum Done {
    Copied { cloned: bool },
    Skipped,
}

impl<T> Placed<T> {
    /// The outcome of an entry that carries no data (links, special files).
    fn outcome(&self) -> Done {
        match self {
            Placed::Done(..) => Done::Copied { cloned: false },
            Placed::Skipped => Done::Skipped,
        }
    }
}

impl Job<'_> {
    /// Copies one non-directory entry with retries; returns the bytes copied. `counted`: the file's
    /// size is already in the progress total.
    pub(super) fn copy_entry(
        &self,
        e: Entry<'_>,
        item: &ItemState,
        prefetched: Option<Prefetched>,
        mut counted: bool,
    ) -> u64 {
        let was_unsized = !counted;
        let bytes = self.attempt_entry(e, item, prefetched, &mut counted);
        // Never opened (symlink, special file, failure): it adds no bytes, so nothing is pending.
        if was_unsized && !counted {
            Progress::sub(&self.sh.progress.files_unsized, 1);
        }
        bytes
    }

    fn attempt_entry(
        &self,
        e: Entry<'_>,
        item: &ItemState,
        mut prefetched: Option<Prefetched>,
        counted: &mut bool,
    ) -> u64 {
        let path = e.src_dir.path().join(e.name);
        let mut attempt = 0;
        loop {
            if self.sh.checkpoint().is_err() {
                return 0;
            }
            let failure = match self.try_entry(&e, &path, prefetched.take(), counted) {
                Ok((done, size)) => return self.count_done(done, size, item),
                Err(f) => f,
            };
            if !self.should_retry(failure, &path, item, &mut attempt) {
                return 0;
            }
        }
    }

    fn count_done(&self, done: Done, size: u64, item: &ItemState) -> u64 {
        let progress = &self.sh.progress;
        match done {
            Done::Skipped => {
                self.skip(item);
                0
            }
            Done::Copied { cloned } => {
                Progress::add(&progress.files_done, 1);
                if cloned {
                    Progress::add(&progress.cloned, 1);
                }
                size
            }
        }
    }

    /// Records a failed attempt, or waits before the next one; true when the entry should be retried.
    fn should_retry(&self, f: Failure, path: &Path, item: &ItemState, attempt: &mut usize) -> bool {
        if is_cancelled(&f.err) {
            return false;
        }
        if is_transient(&f.err) && *attempt < RETRY_BACKOFF.len() {
            let pause = RETRY_BACKOFF[*attempt];
            *attempt += 1;
            log::debug!(
                "retry {} of {} after {pause:?}: {}: {}",
                *attempt,
                RETRY_BACKOFF.len(),
                path.display(),
                f.err
            );
            return self.sh.sleep(pause).is_ok();
        }
        if is_disk_full(&f.err) {
            return self.retry_on_disk_full(f, path, item);
        }
        if f.op == ErrorOp::Unsupported {
            self.sh.record(path, f.op, &f.err, true);
            self.skip(item);
            return false;
        }
        self.fail_state(item, path, f.op, &f.err);
        false
    }

    /// Pauses the job until the user frees space (retry) or gives up on the file.
    fn retry_on_disk_full(&self, f: Failure, path: &Path, item: &ItemState) -> bool {
        match self.sh.disk_full() {
            Ok(DiskFull::Retry) => true,
            Ok(DiskFull::Skip) => {
                self.fail_state(item, path, f.op, &f.err);
                false
            }
            Err(_) => false,
        }
    }

    /// One attempt. Returns the outcome and the logical size (for task batching).
    fn try_entry(
        &self,
        e: &Entry<'_>,
        path: &Path,
        prefetched: Option<Prefetched>,
        counted: &mut bool,
    ) -> Result<(Done, u64), Failure> {
        match e.kind {
            EntryKind::Symlink => self.copy_symlink(e, path),
            EntryKind::Other => self.copy_special(e, path),
            EntryKind::File | EntryKind::Dir => self.copy_file(e, path, prefetched, counted),
        }
    }

    fn copy_symlink(&self, e: &Entry<'_>, path: &Path) -> Result<(Done, u64), Failure> {
        let meta = e.src_dir.stat_at(e.name).at(ErrorOp::Copy)?;
        let placed = self.place(e, path, &meta, ErrorOp::Copy, |n| {
            os::copy_symlink(e.src_dir, e.name, &meta, e.dst_dir, n, &self.roots)
        })?;
        Ok((placed.outcome(), 0))
    }

    fn copy_special(&self, e: &Entry<'_>, path: &Path) -> Result<(Done, u64), Failure> {
        let meta = e.src_dir.stat_at(e.name).at(ErrorOp::Copy)?;
        let placed = self
            .place(e, path, &meta, ErrorOp::Copy, |n| {
                os::copy_special(&meta, e.dst_dir, n)
            })
            .map_err(|f| match f.err.kind() {
                io::ErrorKind::Unsupported => Failure {
                    op: ErrorOp::Unsupported,
                    ..f
                },
                _ => f,
            })?;
        Ok((placed.outcome(), 0))
    }

    fn copy_file(
        &self,
        e: &Entry<'_>,
        path: &Path,
        prefetched: Option<Prefetched>,
        counted: &mut bool,
    ) -> Result<(Done, u64), Failure> {
        let (src, data) = match prefetched {
            Some((src, data)) => (src, Some(data)),
            None => (os::open_file(e.src_dir, e.name).at(ErrorOp::Copy)?, None),
        };
        let meta = *src.meta();
        self.admit(&meta, path, counted)?;

        // The first name of a group is copied by one worker; the others wait for it, then link.
        let claim = self.claim_link(&meta)?;
        if let Some(Claim::Existing(first)) = &claim
            && let Some(done) = self.link_to_first(e, path, &meta, first)
        {
            return Ok((done, 0));
        }
        let leader = match claim {
            Some(Claim::Leader(leader)) => Some(leader),
            _ => None,
        };

        let ctx = self.ctx();
        let verify_failed = Cell::new(false);
        let placed = self
            .place(e, path, &meta, ErrorOp::Copy, |n| {
                #[cfg(test)]
                tests::inject_transient(e.name, n)?;
                let copied =
                    os::copy_file(&ctx, &src, e.src_dir, e.name, e.dst_dir, n, data.as_deref())?;
                self.verify_new(e, path, n, meta.size)
                    .inspect_err(|_| verify_failed.set(true))?;
                Ok(copied)
            })
            .map_err(|f| match verify_failed.get() {
                true => Failure {
                    op: ErrorOp::Verify,
                    ..f
                },
                false => f,
            })?;
        let Placed::Done(copied, final_name) = placed else {
            return Ok((Done::Skipped, 0));
        };
        let cloned = copied.cloned;
        self.finish_file(e, &final_name, copied.warnings, leader);
        Ok((Done::Copied { cloned }, meta.size))
    }

    /// Checks an opened source file before any data moves and makes it the current one.
    fn admit(&self, meta: &Meta, path: &Path, counted: &mut bool) -> Result<(), Failure> {
        if meta.kind != EntryKind::File {
            return Err(io::Error::other(
                "the item changed while it was being copied",
            ))
            .at(ErrorOp::Copy);
        }
        let progress = &self.sh.progress;
        if !*counted {
            Progress::add(&progress.bytes_total, meta.size);
            Progress::sub(&progress.files_unsized, 1);
            *counted = true;
        }
        if meta.size > self.caps.max_file_size {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "the file is too large for the destination filesystem",
            ))
            .at(ErrorOp::Preflight);
        }
        progress.set_current(path, meta.size);
        Ok(())
    }

    /// `None` for a file with a single name.
    fn claim_link(&self, meta: &Meta) -> Result<Option<Claim<'_>>, Failure> {
        if meta.nlink <= 1 {
            return Ok(None);
        }
        self.links
            .claim((meta.dev, meta.ino), self.sh)
            .map(Some)
            .at(ErrorOp::Link)
    }

    /// Links a later name of a group to its first copy. `None`: the first copy is gone or linking is
    /// not allowed, so the data is copied instead.
    fn link_to_first(&self, e: &Entry<'_>, path: &Path, meta: &Meta, first: &Path) -> Option<Done> {
        let linked = self.place(e, path, meta, ErrorOp::Link, |n| {
            os::hard_link(first, e.dst_dir, n)
        });
        match linked {
            Ok(Placed::Done(..)) => {
                Progress::add(&self.sh.progress.bytes_done, meta.size);
                Some(Done::Copied { cloned: false })
            }
            Ok(Placed::Skipped) => Some(Done::Skipped),
            Err(f) => {
                log::debug!(
                    "cannot link {} to {}: {}",
                    path.display(),
                    first.display(),
                    f.err
                );
                None
            }
        }
    }

    /// Verifies a fresh copy before it is placed: a copy that cannot be trusted is removed (a cancel
    /// included), so an overwrite never loses the old file to it.
    fn verify_new(&self, e: &Entry<'_>, src: &Path, name: &OsStr, size: u64) -> io::Result<()> {
        if !self.plan.verify {
            return Ok(());
        }
        let err = match verify::check(self.sh, src, &e.dst_dir.path().join(name)) {
            Ok(()) => return Ok(()),
            Err(err) => err,
        };
        Progress::sub(&self.sh.progress.bytes_done, size);
        if err.kind() == io::ErrorKind::InvalidData {
            log::warn!("verify mismatch: {}: {err}", src.display());
        }
        if let Err(rm) = e.dst_dir.remove_at(name) {
            log::warn!(
                "cannot remove the unverified copy {}: {rm}",
                e.dst_dir.path().join(name).display()
            );
        }
        Err(err)
    }

    /// Publishes the copy to its hardlink group and records metadata warnings.
    fn finish_file(
        &self,
        e: &Entry<'_>,
        final_name: &OsStr,
        warnings: Vec<io::Error>,
        leader: Option<LinkLeader<'_>>,
    ) {
        let dst_path = e.dst_dir.path().join(final_name);
        if let Some(leader) = leader {
            leader.finish(dst_path.clone());
        }
        self.warn(&dst_path, ErrorOp::Metadata, warnings);
    }
}

#[cfg(test)]
mod tests {
    use crate::copy::conflict::{ConflictPolicy, Resolution};
    use crate::copy::plan::Op;
    use crate::copy::{Item, Overrides, Request, TransferHandle};
    use std::ffi::OsStr;
    use std::fs;
    use std::io;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use super::super::dirs::{Entry, Fds};
    use super::super::errors::Failure;
    use super::super::tests::with_move_job;
    use super::super::{ItemState, Job};
    use crate::EntryKind;
    use crate::copy::Meta;
    use crate::copy::progress::{ErrorOp, RunState, Shared};
    use std::cell::Cell;
    use std::path::Path;

    fn retries(job: &Job<'_>, kind: io::ErrorKind, attempt: &mut usize) -> bool {
        let failure = Failure {
            op: ErrorOp::Copy,
            err: kind.into(),
        };
        job.should_retry(failure, Path::new("f"), &ItemState::default(), attempt)
    }

    #[test]
    fn only_transient_errors_are_retried_and_only_a_few_times() {
        let t = tempfile::tempdir().unwrap();
        with_move_job(t.path(), |job| {
            let mut attempt = 0;
            assert!(!retries(job, io::ErrorKind::PermissionDenied, &mut attempt));
            assert!(retries(job, io::ErrorKind::TimedOut, &mut attempt));
            assert_eq!(attempt, 1);
            attempt = super::RETRY_BACKOFF.len();
            assert!(!retries(job, io::ErrorKind::TimedOut, &mut attempt));
        });
    }

    fn resume_once_paused(sh: &Shared) {
        while sh.state() != RunState::Paused {
            thread::yield_now();
        }
        sh.resume();
    }

    #[test]
    fn a_full_disk_waits_for_the_user_to_retry_or_skip() {
        let t = tempfile::tempdir().unwrap();
        with_move_job(t.path(), |job| {
            let sh = job.sh;
            let retried = thread::scope(|s| {
                s.spawn(|| resume_once_paused(sh));
                retries(job, io::ErrorKind::StorageFull, &mut 0)
            });
            assert!(retried);
            sh.skip_disk_full();
            assert!(!retries(job, io::ErrorKind::StorageFull, &mut 0));
        });
    }

    #[test]
    fn a_file_over_the_destination_limit_is_refused() {
        let t = tempfile::tempdir().unwrap();
        with_move_job(t.path(), |job| {
            job.caps.max_file_size = 10;
            let admit = |size| {
                let meta = Meta {
                    kind: EntryKind::File,
                    size,
                    ..Meta::default()
                };
                job.admit(&meta, Path::new("f"), &mut true)
            };
            assert!(admit(10).is_ok());
            let refused = admit(11).err().unwrap();
            assert_eq!(refused.err.kind(), io::ErrorKind::FileTooLarge);
        });
    }

    #[test]
    fn a_copy_that_does_not_verify_is_removed() {
        let t = tempfile::tempdir().unwrap();
        let (src, dst) = (t.path().join("src"), t.path().join("dst"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dst).unwrap();
        fs::write(src.join("f"), b"abc").unwrap();
        with_move_job(t.path(), |job| {
            let fds = Fds::open(&src, &dst).unwrap();
            let entry = Entry {
                src_dir: &fds.src,
                name: OsStr::new("f"),
                kind: EntryKind::File,
                dst_dir: &fds.dst,
                dst_name: OsStr::new("f"),
                keep_both: false,
                answer: Cell::default(),
            };
            let verify = |job: &Job<'_>, data: &[u8]| {
                fs::write(dst.join("part"), data).unwrap();
                job.verify_new(&entry, &src.join("f"), OsStr::new("part"), 3)
            };
            job.plan.verify = true;
            verify(job, b"abc").unwrap();
            assert!(dst.join("part").is_file());
            let wrong = verify(job, b"abd").unwrap_err();
            assert_eq!(wrong.kind(), io::ErrorKind::InvalidData);
            assert!(!dst.join("part").exists());
            job.plan.verify = false;
            verify(job, b"abd").unwrap();
        });
    }

    const FAULTY: &str = "fx-fails-once-transiently.bin";
    static FAIL_NEXT: AtomicBool = AtomicBool::new(false);

    /// Fails the first write to a temp name (an overwrite, after the conflict was answered) of the test's own file.
    pub(super) fn inject_transient(name: &OsStr, target: &OsStr) -> io::Result<()> {
        if name == FAULTY && target != name && FAIL_NEXT.swap(false, Ordering::SeqCst) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }

    #[test]
    fn a_retry_reuses_the_answer_to_a_conflict() {
        let t = tempfile::tempdir().unwrap();
        let (src, dst) = (t.path().join("src"), t.path().join("dst"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(src.join(FAULTY), b"new").unwrap();
        fs::write(dst.join(FAULTY), b"old").unwrap();
        FAIL_NEXT.store(true, Ordering::SeqCst);
        let handle = TransferHandle::new(|| {});
        let req = Request {
            items: vec![Item {
                src: src.join(FAULTY),
                dst: dst.join(FAULTY),
            }],
            op: Op::Copy,
            policy: ConflictPolicy::Ask,
            overrides: Overrides::default(),
        };
        let worker = {
            let handle = handle.clone();
            thread::spawn(move || handle.run(&req))
        };
        let conflict = loop {
            if let Some(c) = handle.conflicts().into_iter().next() {
                break c;
            }
            thread::yield_now();
        };
        handle.answer_conflict(conflict.id, Resolution::Overwrite, false);
        let mut repeated = 0;
        while !worker.is_finished() {
            for again in handle.conflicts() {
                repeated += 1;
                handle.answer_conflict(again.id, Resolution::Overwrite, false);
            }
            thread::yield_now();
        }
        let summary = worker.join().unwrap();
        assert_eq!(summary.files, 1);
        assert!(!FAIL_NEXT.load(Ordering::SeqCst), "the fault was injected");
        assert_eq!(repeated, 0, "the conflict was asked again");
        assert_eq!(fs::read(dst.join(FAULTY)).unwrap(), b"new");
    }
}
