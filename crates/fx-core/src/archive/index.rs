//! The folder tree of an archive, built once per archive version and kept for navigation.

use super::format::Format;
use super::meter::Limits;
use super::names::safe_join;
use super::source::{self, RawEntry};
use crate::listing::{EntryKind, Listing};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Enough for a few tabs and the way back.
const CACHED_ARCHIVES: usize = 4;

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
}

impl Index {
    fn new(max_nodes: u64) -> Self {
        Self {
            dirs: HashMap::from([(PathBuf::new(), HashMap::new())]),
            nodes: 0,
            max_nodes,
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
            self.dirs.entry(path.to_path_buf()).or_default();
        } else if self.dirs.contains_key(path) {
            return Ok(());
        }
        let children = self.dirs.entry(parent.to_path_buf()).or_default();
        if children.insert(name.to_os_string(), node).is_none() {
            self.nodes += 1;
        }
        if self.nodes > self.max_nodes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the archive holds more than {} entries", self.max_nodes),
            ));
        }
        Ok(())
    }

    fn contains(&self, path: &Path) -> bool {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return false;
        };
        self.dirs.get(parent).is_some_and(|c| c.contains_key(name))
    }
}

fn build(path: &Path, format: Format, max_nodes: u64) -> io::Result<Index> {
    let mut index = Index::new(max_nodes);
    match format {
        Format::Zip => scan_zip(path, &mut index)?,
        Format::Tar => scan_plain_tar(path, &mut index)?,
        Format::TarGz | Format::TarZst => scan_compressed_tar(path, format, &mut index)?,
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
    let mut tar = tar::Archive::new(file);
    for entry in tar.entries_with_seek().map_err(bad)? {
        let entry = entry.map_err(bad)?;
        if entry.raw_file_position().saturating_add(entry.size()) > len {
            return Err(source::invalid(Format::Tar, "unexpected end of file"));
        }
        index.add(&source::tar_entry(&entry))?;
    }
    Ok(())
}

fn scan_compressed_tar(path: &Path, format: Format, index: &mut Index) -> io::Result<()> {
    let bad = |e: io::Error| source::invalid(format, e);
    let stream = source::decoder(format, File::open(path)?)?;
    let mut tar = tar::Archive::new(stream);
    for entry in tar.entries().map_err(bad)? {
        index.add(&source::tar_entry(&entry.map_err(bad)?))?;
    }
    Ok(())
}

#[derive(PartialEq)]
struct Version {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
}

/// Most recently used last.
static CACHE: Mutex<Vec<(Version, Arc<Index>)>> = Mutex::new(Vec::new());

fn cached(path: &Path) -> io::Result<Arc<Index>> {
    let meta = fs::metadata(path)?;
    let version = Version {
        path: path.to_path_buf(),
        modified: meta.modified().ok(),
        len: meta.len(),
    };
    if let Some(index) = lookup(&version) {
        return Ok(index);
    }
    let format = Format::from_path(path).ok_or(io::ErrorKind::Unsupported)?;
    // Built outside the lock: a slow scan must not block other archives.
    let index = Arc::new(build(path, format, Limits::default().max_entries)?);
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
pub(crate) fn fill(archive: &Path, inner: &Path, listing: &mut Listing) -> io::Result<()> {
    let index = cached(archive)?;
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
}
