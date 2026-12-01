//! Folder-tree state for the sidebar: which folders are expanded and their cached subfolders.

use crate::type_ahead::TypeAhead;
use fx_core::{Entry, EntryKind, ListOptions, Listing, list_dir, natural_cmp};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Children {
    Loading,
    Loaded(Vec<TreeNode>),
    Failed(String),
}

#[derive(Default)]
pub struct FolderTree {
    pub(crate) expanded: HashSet<PathBuf>,
    pub(crate) children: HashMap<PathBuf, Children>,
    pub(crate) type_ahead: TypeAhead,
}

impl FolderTree {
    pub fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.contains(path)
    }

    /// `None` until a load for `path` was requested.
    pub fn children(&self, path: &Path) -> Option<&Children> {
        self.children.get(path)
    }

    /// The nodes in display order: each root followed by its expanded, loaded descendants.
    pub fn visible(&self, roots: &[TreeNode]) -> Vec<TreeNode> {
        let mut out = Vec::new();
        for root in roots {
            self.push_visible(root, &mut out);
        }
        out
    }

    fn push_visible(&self, node: &TreeNode, out: &mut Vec<TreeNode>) {
        out.push(node.clone());
        let Some(Children::Loaded(children)) = self.children.get(&node.path) else {
            return;
        };
        if !self.is_expanded(&node.path) {
            return;
        }
        for child in children {
            self.push_visible(child, out);
        }
    }
}

/// A folder, or a symlink to one.
pub(crate) fn is_folder(dir: &Path, listing: &Listing, entry: &Entry) -> bool {
    match entry.kind {
        EntryKind::Dir => true,
        EntryKind::Symlink => dir.join(listing.name(entry)).is_dir(),
        EntryKind::File | EntryKind::Other => false,
    }
}

/// Subfolders of `dir` (symlinks to folders included), natural-sorted. Runs on a worker thread.
pub(crate) fn list_children(dir: &Path, show_hidden: bool) -> Result<Vec<TreeNode>, String> {
    let opts = ListOptions {
        metadata: false,
        sort: false,
        ..ListOptions::default()
    };
    let listed = list_dir(dir, &opts)
        .map_err(|e| {
            log::debug!("tree: cannot list {}: {e}", dir.display());
            e.to_string()
        })?
        .listing;
    let mut nodes: Vec<TreeNode> = listed
        .entries
        .iter()
        .filter(|e| show_hidden || !e.hidden)
        .filter(|e| is_folder(dir, &listed, e))
        .map(|e| TreeNode {
            name: listed.name(e).to_string_lossy().into_owned(),
            path: dir.join(listed.name(e)),
        })
        .collect();
    nodes.sort_by(|a, b| natural_cmp(a.name.as_bytes(), b.name.as_bytes()));
    Ok(nodes)
}
