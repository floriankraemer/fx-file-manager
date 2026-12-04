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

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::{ByteRange, Caps, FsResult, FsWriter, RemoveMode, Stat};
    use std::collections::HashMap;
    use std::io::Read;
    use std::path::PathBuf;

    type Tree = HashMap<&'static str, Vec<(&'static str, EntryKind)>>;

    struct FakeFs(Tree);

    impl FileSystem for FakeFs {
        fn caps(&self) -> Caps {
            Caps::NONE
        }

        fn list(&self, path: &RemotePath) -> FsResult<fx_core::Listing> {
            let entries = self
                .0
                .get(path.to_string().as_str())
                .ok_or(FsError::NotFound)?;
            let mut listing = fx_core::Listing::default();
            for (name, kind) in entries {
                listing.push(name.as_ref(), *kind, false, 0)?;
            }
            Ok(listing)
        }

        fn stat(&self, _: &RemotePath) -> FsResult<Stat> {
            Err(FsError::Unsupported)
        }

        fn open_read(&self, _: &RemotePath, _: ByteRange) -> FsResult<Box<dyn Read + Send>> {
            Err(FsError::Unsupported)
        }

        fn create_new(&self, _: &RemotePath, _: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
            Err(FsError::Unsupported)
        }

        fn mkdir(&self, _: &RemotePath) -> FsResult<()> {
            Err(FsError::Unsupported)
        }

        fn rename(&self, _: &RemotePath, _: &RemotePath) -> FsResult<()> {
            Err(FsError::Unsupported)
        }

        fn remove(&self, _: &RemotePath, _: RemoveMode) -> FsResult<()> {
            Err(FsError::Unsupported)
        }
    }

    fn walk_all(tree: Tree, root: &str) -> (Result<WalkStats, FsError>, Vec<String>) {
        let mut seen = Vec::new();
        let result = walk_fs(
            &FakeFs(tree),
            &RemotePath::new(root).unwrap(),
            &mut |path, _| seen.push(path.to_string()),
        );
        seen.sort();
        (result, seen)
    }

    #[test]
    fn walk_counts_every_kind_and_visits_nested_folders() {
        let tree = Tree::from([
            (
                "/",
                vec![
                    ("a", EntryKind::File),
                    ("d", EntryKind::Dir),
                    ("l", EntryKind::Symlink),
                    ("o", EntryKind::Other),
                ],
            ),
            ("/d", vec![("e", EntryKind::Dir), ("b", EntryKind::File)]),
            ("/d/e", vec![("c", EntryKind::File)]),
        ]);
        let (stats, seen) = walk_all(tree, "/");
        let stats = stats.unwrap();
        assert_eq!(
            (
                stats.files,
                stats.dirs,
                stats.symlinks,
                stats.others,
                stats.errors
            ),
            (3, 2, 1, 1, 0)
        );
        assert_eq!(seen, ["/a", "/d", "/d/b", "/d/e", "/d/e/c", "/l", "/o"]);
    }

    #[test]
    fn walk_does_not_descend_into_symlinks() {
        let tree = Tree::from([
            ("/", vec![("l", EntryKind::Symlink)]),
            ("/l", vec![("x", EntryKind::File)]),
        ]);
        let (stats, seen) = walk_all(tree, "/");
        assert_eq!(stats.unwrap().files, 0);
        assert_eq!(seen, ["/l"]);
    }

    #[test]
    fn a_failing_root_is_an_error() {
        let (result, seen) = walk_all(Tree::new(), "/missing");
        assert!(matches!(result, Err(FsError::NotFound)));
        assert!(seen.is_empty());
    }

    #[test]
    fn an_unreadable_subfolder_is_counted_and_the_rest_still_walked() {
        let tree = Tree::from([
            ("/", vec![("bad", EntryKind::Dir), ("ok", EntryKind::Dir)]),
            ("/ok", vec![("f", EntryKind::File)]),
        ]);
        let (stats, seen) = walk_all(tree, "/");
        let stats = stats.unwrap();
        assert_eq!((stats.files, stats.dirs, stats.errors), (1, 2, 1));
        assert!(seen.contains(&"/ok/f".to_owned()));
    }

    #[test]
    fn an_entry_name_that_cannot_be_a_child_is_counted_as_an_error() {
        let tree = Tree::from([("/", vec![("..", EntryKind::File), ("f", EntryKind::File)])]);
        let (stats, seen) = walk_all(tree, "/");
        let stats = stats.unwrap();
        assert_eq!((stats.files, stats.errors), (1, 1));
        assert_eq!(seen, ["/f"]);
    }

    #[test]
    fn fmt_counts_hides_empty_optional_counts() {
        let stats = WalkStats {
            files: 1,
            dirs: 2,
            ..WalkStats::default()
        };
        assert_eq!(fmt_counts(&stats), "1 file, 2 dirs, 0 symlinks");
        let stats = WalkStats {
            files: 0,
            dirs: 1,
            symlinks: 1,
            others: 1,
            errors: 3,
        };
        assert_eq!(
            fmt_counts(&stats),
            "0 files, 1 dir, 1 symlink, 1 other, 3 errors"
        );
    }

    #[test]
    fn parse_reads_server_urls_and_leaves_local_paths() {
        let remote = parse(Path::new("sftp://prod/srv/x")).unwrap().unwrap();
        assert_eq!(remote.server.to_string(), "prod");
        assert_eq!(remote.path.to_string(), "/srv/x");
        assert!(parse(Path::new("/usr/bin")).unwrap().is_none());
        assert!(parse(Path::new("relative/dir")).unwrap().is_none());
        assert!(parse(Path::new("sftp//no-scheme")).unwrap().is_none());
    }

    #[test]
    fn parse_rejects_a_malformed_url_of_a_known_scheme() {
        assert!(parse(Path::new("sftp://prod/a/../../b")).is_err());
        assert!(parse(Path::new("sftp://")).is_err());
    }

    #[test]
    fn local_only_commands_reject_server_locations_by_name() {
        let local = PathBuf::from("/tmp");
        assert!(reject("find", &[&local]).is_ok());
        let remote = PathBuf::from("ftp://box/pub");
        let err = reject("find", &[&local, &remote]).unwrap_err().to_string();
        assert!(
            err.contains("fx find") && err.contains("ftp://box/pub"),
            "{err}"
        );
    }

    #[test]
    fn connect_errors_name_the_server_and_a_missing_feature() {
        let location = parse(Path::new("sftp://prod/")).unwrap().unwrap();
        assert!(connect_error(&location, &FsError::Unsupported).contains("sftp:// support"));
        let text = connect_error(&location, &FsError::Auth("bad".into()));
        assert!(text.contains("cannot connect to `prod`"), "{text}");
    }

    #[test]
    fn a_server_of_another_scheme_is_refused() {
        let location = parse(Path::new("sftp://prod/")).unwrap().unwrap();
        assert!(check_scheme(&location, ProviderKind::Sftp).is_ok());
        let err = check_scheme(&location, ProviderKind::Ftp).unwrap_err();
        assert_eq!(err, "server `prod` is a ftp:// server, not sftp://");
    }

    #[test]
    fn unknown_server_lists_the_known_ones() {
        let location = parse(Path::new("sftp://nope/")).unwrap().unwrap();
        let text = unknown_server(
            &location,
            &ServerBook::default(),
            Path::new("/c/servers.toml"),
        );
        assert_eq!(
            text,
            "unknown server `nope` in /c/servers.toml (known: none saved)"
        );
    }
}
