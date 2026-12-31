use super::load::LoadedEntry;
use super::model::{Kind, MenuEntry, Os};
use crate::bulk_rename::Item;
use crate::i18n::current;
use fx_core::glob_matches;
use std::path::PathBuf;

/// What a menu was opened on, always in a local folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// `{dir}` and the working directory of the command.
    pub folder: PathBuf,
    /// Empty for the empty area of the folder.
    pub items: Vec<Item>,
}

/// One line of the custom part of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuNode {
    Entry {
        /// What `Explorer::run_menu_entry` takes.
        index: usize,
        label: String,
        icon: &'static str,
    },
    Group {
        label: String,
        entries: Vec<MenuNode>,
    },
}

const IGNORE_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// The entries that apply to `selection`, with their index in `entries`.
pub fn entries_for<'a>(
    entries: &'a [LoadedEntry],
    selection: &'a Selection,
) -> impl Iterator<Item = (usize, &'a MenuEntry)> {
    entries
        .iter()
        .map(|loaded| &loaded.entry)
        .enumerate()
        .filter(|(_, entry)| applies(entry, selection))
}

/// [`entries_for`] with grouped entries gathered where their group first appears.
pub fn menu_tree(entries: &[LoadedEntry], selection: &Selection) -> Vec<MenuNode> {
    let mut tree = Vec::new();
    for (index, entry) in entries_for(entries, selection) {
        let node = MenuNode::Entry {
            index,
            label: entry.display_label(current()).to_owned(),
            icon: entry.icon_name(),
        };
        match entry.group.as_deref().filter(|g| !g.is_empty()) {
            Some(group) => add_to_group(&mut tree, group, node),
            None => tree.push(node),
        }
    }
    tree
}

fn add_to_group(tree: &mut Vec<MenuNode>, group: &str, node: MenuNode) {
    let existing = tree.iter_mut().find_map(|n| match n {
        MenuNode::Group { label, entries } if label == group => Some(entries),
        _ => None,
    });
    match existing {
        Some(entries) => entries.push(node),
        None => tree.push(MenuNode::Group {
            label: group.to_owned(),
            entries: vec![node],
        }),
    }
}

fn applies(entry: &MenuEntry, selection: &Selection) -> bool {
    let m = &entry.matches;
    if !m.os.is_empty() && !m.os.contains(&Os::current()) {
        return false;
    }
    if selection.items.is_empty() {
        // The folder itself stands in as the one path; there is no name to filter.
        return m.kind.contains(&Kind::Background) && m.count.allows(1);
    }
    m.count.allows(selection.items.len()) && selection.items.iter().all(|i| item_fits(entry, i))
}

fn item_fits(entry: &MenuEntry, item: &Item) -> bool {
    let m = &entry.matches;
    let kind = if item.is_dir { Kind::Dir } else { Kind::File };
    let name = item.path.file_name().unwrap_or_default().as_encoded_bytes();
    m.kind.contains(&kind)
        && (m.ext.is_empty() || m.ext.iter().any(|ext| has_extension(name, ext)))
        && m.glob
            .as_deref()
            .is_none_or(|glob| glob_matches(glob, name, !IGNORE_CASE))
}

/// Also matches compound extensions such as `tar.gz`. A dot file such as `.rs` has none.
// ponytail: ASCII case folding, like search; full Unicode folding if a non-ASCII extension ever matters
fn has_extension(name: &[u8], ext: &str) -> bool {
    let ext = ext.trim_start_matches('.').as_bytes();
    let Some(dot) = name.len().checked_sub(ext.len() + 1).filter(|&d| d > 0) else {
        return false;
    };
    let tail = &name[dot + 1..];
    let same = match IGNORE_CASE {
        true => tail.eq_ignore_ascii_case(ext),
        false => tail == ext,
    };
    name[dot] == b'.' && same
}
