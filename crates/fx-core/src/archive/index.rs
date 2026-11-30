//! The folder tree of an archive, built once per archive version and kept for navigation.

use super::format::Format;
use super::meter::{self, Limits};
use super::names::safe_join;
use super::source::{self, RawEntry};
use super::tar_stream::{self, Capped};
use crate::copy::Shared;
use crate::listing::{EntryKind, Listing};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Enough for a few tabs and the way back.
const CACHED_ARCHIVES: usize = 4;
/// Bytes of names one index holds, as deep paths repeat their folders in every key.
const MAX_NAME_BYTES: usize = 256 << 20;

#[derive(Clone, Copy)]
struct Node {
    kind: EntryKind,
    size: u64,
    mtime: Option<SystemTime>,
}

/// Folder path inside the archive (empty for the root) to its children.
struct Index {
    dirs: HashMap<PathBuf, HashMap<OsString, Node>>,
    nodes: u64,
    max_nodes: u64,
    name_bytes: usize,
    max_name_bytes: usize,
}

impl Index {
    fn new(max_nodes: u64) -> Self {
        Self {
            dirs: HashMap::from([(PathBuf::new(), HashMap::new())]),
            nodes: 0,
            max_nodes,
            name_bytes: 0,
            max_name_bytes: MAX_NAME_BYTES,
        }
    }

    /// Unsafe names are left out: they must not be navigable.
    fn add(&mut self, entry: &RawEntry) -> io::Result<()> {
        let Ok(path) = safe_join(&entry.name) else {
            return Ok(());
        };
        let node = Node {
            kind: entry.kind,
            size: entry.size,
            mtime: entry.mtime,
        };
        self.insert(&path, node)
    }

    /// Creates the folders implied by `path`. A folder is never replaced by a non-folder.
    fn insert(&mut self, path: &Path, node: Node) -> io::Result<()> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(());
        };
        if !self.dirs.contains_key(parent) {
            let implied = Node {
                kind: EntryKind::Dir,
                size: 0,
                mtime: None,
            };
            self.insert(parent, implied)?;
        }
        if node.kind == EntryKind::Dir {
            self.add_folder(path);
        } else if self.dirs.contains_key(path) {
            return Ok(());
        }
        let children = self.dirs.entry(parent.to_path_buf()).or_default();
        if children.insert(name.to_os_string(), node).is_none() {
            self.nodes += 1;
            self.name_bytes += name.len();
        }
        check_count(self.nodes, self.max_nodes)?;
        if self.name_bytes > self.max_name_bytes {
            return Err(meter::limit("the names in the archive are too long".into()));
        }
        Ok(())
    }

    fn add_folder(&mut self, path: &Path) {
        if !self.dirs.contains_key(path) {
            self.name_bytes += path.as_os_str().len();
            self.dirs.insert(path.to_path_buf(), HashMap::new());
        }
    }

    fn contains(&self, path: &Path) -> bool {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return false;
        };
        self.dirs.get(parent).is_some_and(|c| c.contains_key(name))
    }
}

fn check_count(entries: u64, max: u64) -> io::Result<()> {
    if entries <= max {
        return Ok(());
    }
    Err(meter::limit(format!(
        "more than {max} entries (max_entries)"
    )))
}

fn build(path: &Path, format: Format, limits: Limits) -> io::Result<Index> {
    let mut index = Index::new(limits.max_entries);
    match format {
        Format::Zip => scan_zip(path, &mut index)?,
        Format::Tar => scan_plain_tar(path, &mut index)?,
        Format::TarGz | Format::TarZst => scan_compressed_tar(path, format, limits, &mut index)?,
    }
    Ok(index)
}

fn scan_zip(path: &Path, index: &mut Index) -> io::Result<()> {
    let zip = source::open_zip(path)?;
    for i in 0..zip.len() {
        let entry = zip
            .by_index_data(i)
            .map_err(|e| source::invalid(Format::Zip, e))?;
        index.add(&source::zip_entry(&entry))?;
    }
    Ok(())
}

/// Seeks over file contents, so a cut-off file has to be noticed by its length.
fn scan_plain_tar(path: &Path, index: &mut Index) -> io::Result<()> {
    let bad = |e: io::Error| source::invalid(Format::Tar, e);
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let (file, allowance) = Capped::new(BufReader::new(file));
    let mut tar = tar::Archive::new(file);
    for entry in tar.entries_with_seek().map_err(bad)? {
        let entry = entry.map_err(bad)?;
        allowance.entry(&entry);
        let stored = tar_stream::stored_size(&entry);
        if entry.raw_file_position().saturating_add(stored) > len {
            return Err(source::invalid(Format::Tar, "unexpected end of file"));
        }
        add_tar_entry(index, &entry)?;
    }
    Ok(())
}

fn scan_compressed_tar(
    path: &Path,
    format: Format,
    limits: Limits,
    index: &mut Index,
) -> io::Result<()> {
    // Nothing cancels a listing; the limits are what ends a hostile one.
    let shared = Arc::new(Shared::new(Box::new(|| {})));
    let file = File::open(path)?;
    let mut stream = tar_stream::open(format, file, &shared, limits, limits.max_total_bytes)?;
    let result = read_stream(&mut stream, index);
    result.map_err(|e| match stream.tripped.get() {
        Some(trip) => trip.error(&limits),
        None if meter::is_limit(&e) => e,
        None => source::invalid(format, e),
    })
}

fn read_stream(stream: &mut tar_stream::Stream, index: &mut Index) -> io::Result<()> {
    for entry in stream.tar.entries()? {
        let entry = entry?;
        stream.allowance.entry(&entry);
        add_tar_entry(index, &entry)?;
    }
    Ok(())
}

fn add_tar_entry<R: Read>(index: &mut Index, entry: &tar::Entry<'_, R>) -> io::Result<()> {
    if tar_stream::is_metadata(entry) {
        return Ok(());
    }
    index.add(&source::tar_entry(entry))
}

#[derive(PartialEq)]
struct Version {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
}

/// Most recently used last.
static CACHE: Mutex<Vec<(Version, Arc<Index>)>> = Mutex::new(Vec::new());

fn cached(path: &Path, limits: Limits) -> io::Result<Arc<Index>> {
    let meta = fs::metadata(path)?;
    let version = Version {
        path: path.to_path_buf(),
        modified: meta.modified().ok(),
        len: meta.len(),
    };
    if let Some(index) = lookup(&version) {
        // Built under whatever the limit was then.
        check_count(index.nodes, limits.max_entries)?;
        return Ok(index);
    }
    let format = Format::from_path(path).ok_or(io::ErrorKind::Unsupported)?;
    // Built outside the lock: a slow scan must not block other archives.
    let index = Arc::new(build(path, format, limits)?);
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|(v, _)| v.path != version.path);
    if cache.len() >= CACHED_ARCHIVES {
        cache.remove(0);
    }
    cache.push((version, Arc::clone(&index)));
    Ok(index)
}

fn lookup(version: &Version) -> Option<Arc<Index>> {
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let at = cache.iter().position(|(v, _)| v == version)?;
    let hit = cache.remove(at);
    let index = Arc::clone(&hit.1);
    cache.push(hit);
    Some(index)
}

/// Appends the direct children of the folder `inner` of `archive`.
pub(crate) fn fill(
    archive: &Path,
    inner: &Path,
    limits: Limits,
    listing: &mut Listing,
) -> io::Result<()> {
    let index = cached(archive, limits)?;
    let Some(children) = index.dirs.get(inner) else {
        return Err(match index.contains(inner) {
            true => io::ErrorKind::NotADirectory.into(),
            false => io::ErrorKind::NotFound.into(),
        });
    };
    for (name, node) in children {
        let hidden = name.as_encoded_bytes().starts_with(b".");
        listing.push(name, node.kind, hidden, 0)?;
        if let Some(entry) = listing.entries.last_mut() {
            entry.size = (node.kind != EntryKind::Dir).then_some(node.size);
            entry.modified = node.mtime;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: EntryKind) -> RawEntry {
        RawEntry {
            name: name.into(),
            kind,
            size: 1,
            mtime: None,
            mode: None,
        }
    }

    #[test]
    fn folders_are_implied_and_win_over_files_of_the_same_name() {
        let mut index = Index::new(10);
        for (name, kind) in [
            ("a", EntryKind::File),
            ("a/b/c", EntryKind::File),
            ("a", EntryKind::File),
            ("../escape", EntryKind::File),
        ] {
            index.add(&entry(name, kind)).unwrap();
        }
        assert!(index.dirs.contains_key(Path::new("a/b")));
        assert_eq!(
            index.dirs[Path::new("")]["a".as_ref() as &std::ffi::OsStr].kind,
            EntryKind::Dir
        );
        assert_eq!(index.dirs[Path::new("")].len(), 1);
        assert_eq!(index.nodes, 3);
    }

    #[test]
    fn the_entry_cap_counts_implied_folders() {
        let mut index = Index::new(2);
        index.add(&entry("a/b", EntryKind::File)).unwrap();
        let err = index.add(&entry("c", EntryKind::File)).unwrap_err();
        assert!(err.to_string().contains("more than 2 entries"), "{err}");
    }

    #[test]
    fn the_name_bytes_are_capped() {
        let mut index = Index::new(100);
        index.max_name_bytes = 20;
        index.add(&entry("abc/def", EntryKind::File)).unwrap();
        let name = "g".repeat(20);
        let err = index.add(&entry(&name, EntryKind::File)).unwrap_err();
        assert!(err.to_string().contains("too long"), "{err}");
    }
}
