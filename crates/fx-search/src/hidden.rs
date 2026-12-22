//! Path helpers shared by every engine: the relative path a glob sees and the hidden flag of a hit.

use std::fs::Metadata;
use std::path::Path;

/// `dir` relative to `root` with a trailing `/`, or empty for the root itself.
pub(crate) fn relative_prefix(root: &Path, dir: &Path) -> Vec<u8> {
    let rel = dir.strip_prefix(root).unwrap_or(dir);
    let mut bytes = rel.as_os_str().as_encoded_bytes().to_vec();
    if cfg!(windows) {
        bytes
            .iter_mut()
            .filter(|b| **b == b'\\')
            .for_each(|b| *b = b'/');
    }
    if !bytes.is_empty() {
        bytes.push(b'/');
    }
    bytes
}

/// Some folder between `root` (exclusive) and `dir` starts with a dot.
/// Hidden attributes of ancestors are not tracked; only the dot convention is.
pub(crate) fn below_dot_dir(root: &Path, dir: &Path) -> bool {
    dir.strip_prefix(root).is_ok_and(|rel| {
        rel.components()
            .any(|c| c.as_os_str().as_encoded_bytes().first() == Some(&b'.'))
    })
}

/// `path` relative to `root` with `/` separators, or `None` for the root itself and for paths outside it.
pub(crate) fn relative_bytes(root: &Path, path: &Path) -> Option<Vec<u8>> {
    let rel = path.strip_prefix(root).ok()?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let mut bytes = relative_prefix(root, path);
    bytes.pop();
    Some(bytes)
}

/// Hidden by its own dot-name or platform attribute, or below a dot folder under `root`.
pub(crate) fn is_hidden(root: &Path, path: &Path, meta: &Metadata) -> bool {
    let dot_name = path
        .file_name()
        .is_some_and(|n| n.as_encoded_bytes().first() == Some(&b'.'));
    dot_name
        || has_hidden_attribute(meta)
        || path.parent().is_some_and(|dir| below_dot_dir(root, dir))
}

#[cfg(windows)]
fn has_hidden_attribute(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[cfg(target_os = "macos")]
fn has_hidden_attribute(meta: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const UF_HIDDEN: u32 = 0x8000;
    meta.st_flags() & UF_HIDDEN != 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn has_hidden_attribute(_meta: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_ancestors_are_found_below_the_root_only() {
        let root = Path::new("/r/.cfg");
        assert!(!below_dot_dir(root, root));
        assert!(!below_dot_dir(root, &root.join("a")));
        assert!(below_dot_dir(root, &root.join("a").join(".git").join("b")));
    }

    #[test]
    fn relative_prefix_is_empty_at_root_and_slash_terminated_below() {
        let root = Path::new("/r");
        assert!(relative_prefix(root, root).is_empty());
        assert_eq!(relative_prefix(root, &root.join("a").join("b")), b"a/b/");
    }

    #[test]
    fn relative_bytes_excludes_root_and_outsiders() {
        let root = Path::new("/r");
        assert_eq!(relative_bytes(root, root), None);
        assert_eq!(relative_bytes(root, Path::new("/x/a")), None);
        assert_eq!(
            relative_bytes(root, &root.join("a").join("b")).unwrap(),
            b"a/b"
        );
    }
}
