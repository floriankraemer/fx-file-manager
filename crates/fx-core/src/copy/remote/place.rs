//! Exclusive creates and what happens on a name clash.

use super::endpoint::{Endpoint, io_error};
use super::{Ctx, FileJob};
use crate::copy::Meta;
use crate::copy::Time;
use crate::copy::conflict::{self, Conflict, Resolution, keep_both_name, temp_name};
use crate::copy::plan::Op;
use crate::copy::progress::ErrorOp;
use crate::fs::{FsWriter, RemoveMode, Stat};
use crate::{EntryKind, FsError, FsResult};
use std::io;
use std::time::SystemTime;

/// Remote clocks and listings are rarely finer than a second.
const MTIME_GRANULARITY_NS: u64 = 1_000_000_000;

/// A file being written at `at`; when `replaces` is set, `at` is a staging name that takes its place on commit.
pub(super) struct Placed {
    pub(super) writer: Box<dyn FsWriter>,
    pub(super) at: Endpoint,
    pub(super) replaces: Option<Endpoint>,
}

pub(super) fn meta_of(kind: EntryKind, size: Option<u64>, modified: Option<SystemTime>) -> Meta {
    Meta {
        kind,
        size: size.unwrap_or(0),
        mtime: modified.map(Time::from_system_time).unwrap_or_default(),
        ..Meta::default()
    }
}

fn stat_meta(stat: &Stat) -> Meta {
    meta_of(stat.kind, stat.size, stat.modified)
}

fn create(at: &Endpoint, len: u64) -> FsResult<Box<dyn FsWriter>> {
    at.fs().create_new(at.path(), Some(len))
}

/// The first of `name (2)`, `name (3)`, ... beside `taken` that `create` can claim.
fn first_free<T>(
    taken: &Endpoint,
    mut create: impl FnMut(&Endpoint) -> FsResult<T>,
) -> io::Result<(T, Endpoint)> {
    for n in 2.. {
        let at = taken.sibling(&keep_both_name(taken.name(), n))?;
        match create(&at) {
            Ok(made) => return Ok((made, at)),
            Err(FsError::AlreadyExists) => {}
            Err(e) => return Err(io_error(e)),
        }
    }
    unreachable!("unbounded range")
}

impl Ctx<'_> {
    /// `None` when the clash was answered with skip.
    pub(super) fn place_file(&self, job: &FileJob) -> io::Result<Option<Placed>> {
        let len = job.meta.size;
        match create(&job.dst, len) {
            Ok(writer) => Ok(Some(fresh(writer, &job.dst))),
            Err(FsError::AlreadyExists) => self.place_on_clash(job),
            Err(e) => Err(io_error(e)),
        }
    }

    fn place_on_clash(&self, job: &FileJob) -> io::Result<Option<Placed>> {
        match self.resolution(&job.src, &job.meta, &job.dst)? {
            Resolution::Skip => Ok(None),
            Resolution::KeepBoth => {
                let (writer, at) = first_free(&job.dst, |at| create(at, job.meta.size))?;
                Ok(Some(fresh(writer, &at)))
            }
            Resolution::Overwrite => {
                ensure_replaceable(&job.dst, job.meta.kind)?;
                replace(job).map(Some)
            }
        }
    }

    /// The folder to fill: `dst` itself (new, or merged into an existing folder), a numbered sibling,
    /// or `None` when the user skipped it.
    pub(super) fn make_dir(&self, src: &Endpoint, dst: &Endpoint) -> io::Result<Option<Endpoint>> {
        match dst.fs().mkdir(dst.path()) {
            Ok(()) => Ok(Some(dst.clone())),
            Err(FsError::AlreadyExists) => self.dir_on_clash(src, dst),
            Err(e) => Err(io_error(e)),
        }
    }

    fn dir_on_clash(&self, src: &Endpoint, dst: &Endpoint) -> io::Result<Option<Endpoint>> {
        let existing = dst.fs().stat(dst.path()).map_err(io_error)?;
        if existing.kind == EntryKind::Dir {
            return Ok(Some(dst.clone()));
        }
        let meta = meta_of(EntryKind::Dir, None, None);
        match self.resolution(src, &meta, dst)? {
            Resolution::Skip => Ok(None),
            Resolution::KeepBoth => {
                let ((), at) = first_free(dst, |at| at.fs().mkdir(at.path()))?;
                Ok(Some(at))
            }
            Resolution::Overwrite => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a file is in the way of the folder",
            )),
        }
    }

    /// The policy's answer, or the user's when the policy is `Ask`. A clash with the source itself is never overwritten.
    fn resolution(
        &self,
        src: &Endpoint,
        src_meta: &Meta,
        dst: &Endpoint,
    ) -> io::Result<Resolution> {
        if src.is_same_entry(dst) {
            return Ok(match self.op {
                Op::Copy => Resolution::KeepBoth,
                Op::Move => Resolution::Skip,
            });
        }
        let existing = dst.fs().stat(dst.path()).map_err(io_error)?;
        let dst_meta = stat_meta(&existing);
        let decided = conflict::resolve(self.policy, src_meta, &dst_meta, MTIME_GRANULARITY_NS);
        match decided {
            Some(resolution) => Ok(resolution),
            None => self.sh.ask(Conflict::new(
                &src.shown(),
                src_meta,
                &dst.shown(),
                &dst_meta,
            )),
        }
    }
}

/// Replacing a folder with a file, or the reverse, would delete a whole tree or leave a half-merged one.
fn ensure_replaceable(dst: &Endpoint, source_kind: EntryKind) -> io::Result<()> {
    let existing = dst.fs().stat(dst.path()).map_err(io_error)?;
    if existing.kind == source_kind {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "an entry of another kind is in the way",
    ))
}

fn fresh(writer: Box<dyn FsWriter>, at: &Endpoint) -> Placed {
    Placed {
        writer,
        at: at.clone(),
        replaces: None,
    }
}

impl Ctx<'_> {
    /// Puts the staged file in the place of `target`. The old file is moved aside first and comes back if the
    /// swap fails, so no failure loses it; the staging name never outlives a failed swap.
    pub(super) fn swap_in(&self, staging: &Endpoint, target: &Endpoint) -> io::Result<()> {
        let swapped = self.swap(staging, target);
        if swapped.is_err() {
            self.discard(staging);
        }
        swapped
    }

    fn swap(&self, staging: &Endpoint, target: &Endpoint) -> io::Result<()> {
        let fs = staging.fs();
        let backup = target.sibling(&temp_name(target.name()))?;
        fs.rename(target.path(), backup.path()).map_err(io_error)?;
        if let Err(e) = fs.rename(staging.path(), target.path()) {
            return Err(match fs.rename(backup.path(), target.path()) {
                Ok(()) => io_error(e),
                Err(_) => stranded(&e, &backup),
            });
        }
        self.discard(&backup);
        Ok(())
    }

    /// A leftover is reported, not failed: the copy itself is complete.
    fn discard(&self, leftover: &Endpoint) {
        let removed = leftover.fs().remove(leftover.path(), RemoveMode::File);
        let Err(e) = removed else { return };
        self.sh
            .record(&leftover.shown(), ErrorOp::Remove, &io_error(e), true);
    }
}

fn stranded(cause: &FsError, backup: &Endpoint) -> io::Error {
    io::Error::other(format!(
        "{cause}; the previous file was kept as {}",
        backup.shown().display()
    ))
}

/// Servers have no atomic replace: the new content is staged beside the target and swapped in by rename
/// once complete, so a failed upload never destroys the old file.
fn replace(job: &FileJob) -> io::Result<Placed> {
    if !job.dst.fs().caps().rename {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this server cannot replace a file",
        ));
    }
    let staging = job.dst.sibling(&temp_name(job.dst.name()))?;
    let writer = create(&staging, job.meta.size).map_err(io_error)?;
    Ok(Placed {
        writer,
        at: staging,
        replaces: Some(job.dst.clone()),
    })
}
