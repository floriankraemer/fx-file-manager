use super::matching::Selection;
use super::model::MenuEntry;
use super::placeholders::{Segment, segments, vars};
use crate::bulk_rename::Item;
use std::ffi::{OsStr, OsString};

/// One process to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// Program and arguments, or the script alone for a shell entry.
    pub argv: Vec<OsString>,
    /// Variables added to the environment.
    pub env: Vec<(&'static str, OsString)>,
    pub shell: bool,
}

/// The processes `entry` starts for `selection`: one per selected path when an argument names a single
/// path, else one. Names are never converted to text, so non-UTF-8 names survive.
pub fn expand(entry: &MenuEntry, selection: &Selection) -> Vec<Invocation> {
    let background = [Item {
        path: selection.folder.clone(),
        is_dir: true,
    }];
    let items: &[Item] = match selection.items.is_empty() {
        true => &background,
        false => &selection.items,
    };
    if entry.shell {
        return vec![script(entry, selection, items)];
    }
    let per_path = entry
        .command
        .iter()
        .flat_map(|arg| vars(arg))
        .any(|name| matches!(name, "path" | "name" | "stem"));
    let runs = if per_path { items.len() } else { 1 };
    items[..runs]
        .iter()
        .map(|item| Invocation {
            argv: argv(&entry.command, selection, items, item),
            env: Vec::new(),
            shell: false,
        })
        .collect()
}

fn script(entry: &MenuEntry, selection: &Selection, items: &[Item]) -> Invocation {
    let first = &items[0];
    let paths: Vec<&OsStr> = items.iter().map(|i| i.path.as_os_str()).collect();
    Invocation {
        argv: vec![entry.command.join(" ").into()],
        env: vec![
            ("FX_PATH", first.path.clone().into()),
            ("FX_PATHS", paths.join(OsStr::new("\n"))),
            ("FX_DIR", selection.folder.clone().into()),
            ("FX_NAME", name(first).to_owned()),
            ("FX_STEM", stem(first).to_owned()),
        ],
        shell: true,
    }
}

fn argv(command: &[String], selection: &Selection, all: &[Item], item: &Item) -> Vec<OsString> {
    let mut out = Vec::new();
    for arg in command {
        if arg == "{paths}" {
            out.extend(all.iter().map(|i| i.path.clone().into_os_string()));
            continue;
        }
        out.push(fill(arg, selection, item));
    }
    out
}

fn fill(arg: &str, selection: &Selection, item: &Item) -> OsString {
    let mut out = OsString::new();
    for segment in segments(arg) {
        match segment {
            Segment::Text(text) => out.push(text),
            Segment::Var("path") => out.push(&item.path),
            Segment::Var("dir") => out.push(&selection.folder),
            Segment::Var("name") => out.push(name(item)),
            Segment::Var("stem") => out.push(stem(item)),
            Segment::Var(other) => out.push(format!("{{{other}}}")),
        }
    }
    out
}

/// A root such as `/` has no name of its own and stands for itself.
fn name(item: &Item) -> &OsStr {
    item.path.file_name().unwrap_or(item.path.as_os_str())
}

/// Folder names keep their dots.
fn stem(item: &Item) -> &OsStr {
    match item.is_dir {
        true => name(item),
        false => item.path.file_stem().unwrap_or(name(item)),
    }
}
