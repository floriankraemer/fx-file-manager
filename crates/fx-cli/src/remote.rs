//! Saved-server locations (`sftp://prod-api/srv`) for the listing subcommands.

use crate::{fmt_duration, plural, write_listing};
use fx_app::ServerBook;
use fx_core::{
    EntryKind, FileSystem, FsError, Location, ProviderKind, RemoteLocation, RemotePath, WalkStats,
};
use fx_remote::{connect, load_secrets};
use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

type CliResult = Result<(), Box<dyn Error>>;

/// `None` for a local path. A URL of a known scheme must be well formed.
pub(crate) fn parse(arg: &Path) -> Result<Option<RemoteLocation>, Box<dyn Error>> {
    let Some(text) = arg.to_str() else {
        return Ok(None);
    };
    match Location::parse(text)? {
        Location::Remote(remote) => Ok(Some(remote)),
        Location::Local(_) => Ok(None),
    }
}

/// Subcommands that only work on local paths call this so a URL is not mistaken for a relative path.
pub(crate) fn reject(command: &str, args: &[&Path]) -> CliResult {
    for arg in args {
        if parse(arg)?.is_some() {
            return Err(format!(
                "`fx {command}` does not support server locations yet: {}",
                arg.display()
            )
            .into());
        }
    }
    Ok(())
}

pub(crate) fn list(location: &RemoteLocation, metadata: bool, quiet: bool) -> CliResult {
    let fs = open(location)?;
    let start = Instant::now();
    let listing = fs
        .list(&location.path)
        .map_err(|e| list_error(location, &e))?;
    let elapsed = start.elapsed();
    if !quiet {
        write_listing(&listing, metadata)?;
    }
    eprintln!(
        "{} · {} · {}",
        plural(listing.len() as u64, "entry", "entries"),
        fmt_duration(elapsed),
        location.kind.scheme(),
    );
    Ok(())
}

pub(crate) fn walk(location: &RemoteLocation, print: bool) -> CliResult {
    let fs = open(location)?;
    let mut out = BufWriter::with_capacity(64 * 1024, io::stdout());
    let start = Instant::now();
    let mut write_failure = None;
    let stats = walk_fs(fs.as_ref(), &location.path, &mut |path, _| {
        if print && write_failure.is_none() {
            let url = RemoteLocation {
                path: path.clone(),
                ..location.clone()
            };
            write_failure = writeln!(out, "{url}").err();
        }
    })
    .map_err(|e| list_error(location, &e))?;
    out.flush()?;
    if let Some(e) = write_failure {
        return Err(e.into());
    }
    eprintln!(
        "{} · {} · {}",
        fmt_counts(&stats),
        fmt_duration(start.elapsed()),
        location.kind.scheme(),
    );
    Ok(())
}

fn fmt_counts(s: &WalkStats) -> String {
    let counts = [
        Some(plural(s.files, "file", "files")),
        Some(plural(s.dirs, "dir", "dirs")),
        Some(plural(s.symlinks, "symlink", "symlinks")),
        (s.others > 0).then(|| plural(s.others, "other", "others")),
        (s.errors > 0).then(|| plural(s.errors, "error", "errors")),
    ];
    counts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Lists `root` recursively without following symlinks. Only a failing root is an error; folders
/// below it that cannot be read are counted and reported on stderr.
pub(crate) fn walk_fs(
    fs: &dyn FileSystem,
    root: &RemotePath,
    on_entry: &mut dyn FnMut(&RemotePath, EntryKind),
) -> Result<WalkStats, FsError> {
    let mut stats = WalkStats::default();
    let mut pending = vec![root.clone()];
    let mut first = true;
    while let Some(dir) = pending.pop() {
        let listing = match fs.list(&dir) {
            Ok(listing) => listing,
            Err(e) if first => return Err(e),
            Err(e) => {
                eprintln!("unreadable: {dir}: {e}");
                stats.errors += 1;
                continue;
            }
        };
        first = false;
        for entry in &listing.entries {
            let name = listing.name(entry).to_string_lossy();
            let Ok(path) = dir.child(&name) else {
                stats.errors += 1;
                continue;
            };
            count(&mut stats, entry.kind);
            on_entry(&path, entry.kind);
            if entry.kind == EntryKind::Dir {
                pending.push(path);
            }
        }
    }
    Ok(stats)
}

fn count(stats: &mut WalkStats, kind: EntryKind) {
    match kind {
        EntryKind::File => stats.files += 1,
        EntryKind::Dir => stats.dirs += 1,
        EntryKind::Symlink => stats.symlinks += 1,
        EntryKind::Other => stats.others += 1,
    }
}

fn list_error(location: &RemoteLocation, e: &FsError) -> String {
    format!("{location}: {e}")
}

fn open(location: &RemoteLocation) -> Result<Arc<dyn FileSystem>, String> {
    let book_path =
        ServerBook::path().ok_or("no config directory, so no saved servers can be found")?;
    let book = ServerBook::load_from(&book_path);
    let profile = book
        .profile(&location.server)
        .ok_or_else(|| unknown_server(location, &book, &book_path))?;
    check_scheme(location, profile.kind())?;
    let secrets = load_secrets(profile).map_err(|e| {
        format!(
            "cannot read the saved secrets of `{}`: {e}",
            location.server
        )
    })?;
    connect(profile, &secrets).map_err(|e| connect_error(location, &e))
}

fn unknown_server(location: &RemoteLocation, book: &ServerBook, book_path: &Path) -> String {
    let known: Vec<&str> = book.servers.iter().map(|s| s.id.as_str()).collect();
    let known = if known.is_empty() {
        "none saved".to_owned()
    } else {
        known.join(", ")
    };
    format!(
        "unknown server `{}` in {} (known: {known})",
        location.server,
        book_path.display()
    )
}

fn check_scheme(location: &RemoteLocation, actual: ProviderKind) -> Result<(), String> {
    if location.kind == actual {
        return Ok(());
    }
    Err(format!(
        "server `{}` is a {}:// server, not {}://",
        location.server,
        actual.scheme(),
        location.kind.scheme()
    ))
}

fn connect_error(location: &RemoteLocation, e: &FsError) -> String {
    match e {
        FsError::Unsupported => format!(
            "this build of fx has no {}:// support (cargo feature off)",
            location.kind.scheme()
        ),
        _ => format!("cannot connect to `{}`: {e}", location.server),
    }
}
