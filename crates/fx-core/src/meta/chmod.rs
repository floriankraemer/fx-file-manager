//! Writes mode bits and group on Linux and macOS. Symlinks are never followed.

use super::{ApplyReport, ModeChange, PERMISSION_BITS, PermissionChange, TooDeep};
use crate::walk::WalkControl;
use rustix::fd::{AsRawFd, BorrowedFd, OwnedFd};
use rustix::fs::{AtFlags, CWD, Dir, FileType, Gid, Mode, OFlags, Stat, chownat, openat, statat};
use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Every level holds a stack frame and an open folder, so recursion stops here, well below the
/// descriptor limits (256 on macOS).
const MAX_DEPTH: usize = 128;

/// Applies `change` to `paths`, collecting failures instead of stopping at them.
pub fn apply_permissions(
    paths: &[PathBuf],
    change: &PermissionChange,
    control: &WalkControl,
) -> ApplyReport {
    let mut run = Run {
        change: *change,
        control,
        report: ApplyReport::default(),
    };
    for path in paths {
        match CString::new(path.as_os_str().as_bytes()) {
            Ok(name) => run.entry(CWD, &name, path, 0),
            Err(err) => run.report.fail(path.clone(), err.into()),
        }
    }
    run.report
}

struct Run<'a> {
    change: PermissionChange,
    control: &'a WalkControl,
    report: ApplyReport,
}

impl Run<'_> {
    /// `name` is looked up in `dir`; `path` only names it in reports. A selected entry has
    /// depth 0, one reached by recursion more.
    fn entry(&mut self, dir: BorrowedFd<'_>, name: &CStr, path: &Path, depth: usize) {
        if self.control.is_cancelled() {
            return;
        }
        let stat = match statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(err) => return self.report.fail(path.to_path_buf(), err.into()),
        };
        if self.change.recursive && file_type(&stat) == FileType::Directory {
            self.grant(dir, name, &stat);
            self.inside(dir, name, path, depth);
        }
        match self.write(dir, name, &stat, depth > 0) {
            Ok(true) => self.report.changed += 1,
            Ok(false) => {}
            Err(err) => self.report.fail(path.to_path_buf(), err),
        }
    }

    /// Adds the new bits before entering a folder, so that granting access to a locked one works.
    /// Bits are only taken away after its content is done.
    fn grant(&self, dir: BorrowedFd<'_>, name: &CStr, stat: &Stat) {
        let mode = mode_of(stat);
        let granted = mode | self.change.mode.set;
        if granted != mode {
            // A refusal shows up again, and is reported, when the final mode is written.
            let _ = chmod(dir, name, granted);
        }
    }

    fn inside(&mut self, dir: BorrowedFd<'_>, name: &CStr, path: &Path, depth: usize) {
        if depth >= MAX_DEPTH {
            let error = io::Error::other(TooDeep);
            return self.report.fail(path.to_path_buf(), error);
        }
        let (folder, names) = match open_folder(dir, name) {
            Ok(opened) => opened,
            Err(err) => return self.report.fail(path.to_path_buf(), err),
        };
        for child in names {
            let child_path = path.join(OsStr::from_bytes(child.as_bytes()));
            self.entry(
                rustix::fd::AsFd::as_fd(&folder),
                &child,
                &child_path,
                depth + 1,
            );
        }
    }

    /// Returns false when the entry already is as asked.
    fn write(
        &self,
        dir: BorrowedFd<'_>,
        name: &CStr,
        stat: &Stat,
        inside: bool,
    ) -> io::Result<bool> {
        let mode = mode_of(stat);
        let group = self.change.group.filter(|&gid| gid != stat.st_gid);
        let Plan { wanted, write_mode } = plan(
            self.change.mode,
            mode,
            file_type(stat),
            group.is_some(),
            inside,
        );
        if let Some(gid) = group {
            let gid = Some(Gid::from_raw(gid));
            chownat(dir, name, None, gid, AtFlags::SYMLINK_NOFOLLOW)?;
        }
        if write_mode {
            chmod(dir, name, wanted)?;
        }
        Ok(group.is_some() || write_mode)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Plan {
    wanted: u32,
    write_mode: bool,
}

/// What to write to an entry of `kind` with `mode`; `regroup` is whether its group changes.
fn plan(change: ModeChange, mode: u32, kind: FileType, regroup: bool, inside: bool) -> Plan {
    let asked = change;
    let change = match inside && kind != FileType::Directory {
        true => executable_only_if_so(change, mode),
        false => change,
    };
    let mut wanted = change.apply(mode);
    if regroup && kind == FileType::RegularFile {
        wanted = without_old_set_id(wanted, change);
    }
    // A symlink has no mode of its own, and writing it would reach for the target.
    let link = kind == FileType::Symlink;
    // Changing the group may drop bits, so a mode change is written again after it.
    let rewrite = regroup && !asked.is_empty();
    Plan {
        wanted,
        write_mode: !link && (wanted != mode || rewrite),
    }
}

/// `chmod`'s `X`: recursion lets a folder be entered without turning the files in it into programs.
fn executable_only_if_so(change: ModeChange, mode: u32) -> ModeChange {
    const EXECUTE: u32 = 0o111;
    if mode & EXECUTE != 0 {
        return change;
    }
    ModeChange {
        set: change.set & !EXECUTE,
        ..change
    }
}

/// A program must not start to run as the new group, so only set-id bits asked for stay.
fn without_old_set_id(mode: u32, change: ModeChange) -> u32 {
    const SET_ID: u32 = 0o6000;
    mode & !(SET_ID & !change.set)
}

fn file_type(stat: &Stat) -> FileType {
    FileType::from_raw_mode(stat.st_mode)
}

fn mode_of(stat: &Stat) -> u32 {
    widen(stat.st_mode) & PERMISSION_BITS
}

/// `st_mode` is narrower than 32 bits on macOS.
fn widen(mode: impl Into<u32>) -> u32 {
    mode.into()
}

/// `fchmodat` that refuses symlinks, which rustix does not offer on Linux.
fn chmod(dir: BorrowedFd<'_>, name: &CStr, mode: u32) -> io::Result<()> {
    // SAFETY: `dir` is an open descriptor (or `AT_FDCWD`) and `name` is NUL-terminated;
    // both outlive the call, which keeps no pointer.
    let code = unsafe {
        libc::fchmodat(
            dir.as_raw_fd(),
            name.as_ptr(),
            mode as libc::mode_t,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    match code {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// The folder and the names in it. A symlink put in its place meanwhile is refused.
fn open_folder(dir: BorrowedFd<'_>, name: &CStr) -> io::Result<(OwnedFd, Vec<CString>)> {
    // Read-only is the absence of a write flag.
    let flags = OFlags::DIRECTORY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    let folder = openat(dir, name, flags, Mode::empty())?;
    let mut names = Vec::new();
    for entry in Dir::read_from(&folder)? {
        let name = entry?.file_name().to_owned();
        if !matches!(name.as_bytes(), b"." | b"..") {
            names.push(name);
        }
    }
    Ok((folder, names))
}

#[cfg(test)]
mod tests;
