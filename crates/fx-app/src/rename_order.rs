//! Orders renames of one batch so no step meets a name that is still taken. Pure: free names are asked of the caller.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
}

type Pair = (PathBuf, PathBuf);

/// Name comparison key. Case is always folded, so a case-only rename is never trusted to a single step.
pub(crate) fn fold(name: &OsStr) -> String {
    name.to_string_lossy().to_lowercase()
}

fn fold_file_name(path: &Path) -> String {
    path.file_name().map(fold).unwrap_or_default()
}

fn case_only(pair: &Pair) -> bool {
    pair.0 != pair.1 && fold_file_name(&pair.0) == fold_file_name(&pair.1)
}

/// Deepest directories first, so a folder is renamed only after everything inside it.
/// Within a directory: case-only renames to a temp name, free targets and chains, cycles via a temp name, temp names to their final case.
pub(crate) fn order(renames: &[Pair], is_free: impl Fn(&Path) -> bool) -> Vec<Move> {
    let mut temps = Temps::new(renames, is_free);
    let mut out = Vec::with_capacity(renames.len());
    for indices in dirs_deepest_first(renames) {
        order_dir(renames, &indices, &mut temps, &mut out);
    }
    out
}

fn dirs_deepest_first(renames: &[Pair]) -> Vec<Vec<usize>> {
    let mut by_dir: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (i, pair) in renames.iter().enumerate() {
        by_dir
            .entry(pair.0.parent().unwrap_or(Path::new("")))
            .or_default()
            .push(i);
    }
    let mut dirs: Vec<_> = by_dir.into_iter().collect();
    dirs.sort_unstable_by_key(|(dir, _)| (Reverse(dir.components().count()), *dir));
    dirs.into_iter().map(|(_, indices)| indices).collect()
}

fn order_dir<F: Fn(&Path) -> bool>(
    renames: &[Pair],
    indices: &[usize],
    temps: &mut Temps<F>,
    out: &mut Vec<Move>,
) {
    let mut finals = Vec::new();
    let mut regular = Vec::with_capacity(indices.len());
    for pair in indices.iter().map(|&i| &renames[i]) {
        if pair.0 == pair.1 {
            continue;
        }
        if !case_only(pair) {
            regular.push(pair);
            continue;
        }
        let temp = temps.pick(&pair.0);
        out.push(Move {
            from: pair.0.clone(),
            to: temp.clone(),
        });
        finals.push(Move {
            from: temp,
            to: pair.1.clone(),
        });
    }
    order_regular(&regular, temps, out);
    out.extend(finals);
}

/// Each target is the source of at most one other item, so the dependencies form chains and cycles.
/// `waiting[j]` is the item whose target is the source of item `j`: it runs right after `j`.
fn order_regular<F: Fn(&Path) -> bool>(
    regular: &[&Pair],
    temps: &mut Temps<F>,
    out: &mut Vec<Move>,
) {
    let by_source: HashMap<String, usize> = regular
        .iter()
        .enumerate()
        .map(|(i, pair)| (fold_file_name(&pair.0), i))
        .collect();
    let mut waiting = HashMap::new();
    let mut roots = Vec::new();
    for (i, pair) in regular.iter().enumerate() {
        match by_source.get(&fold_file_name(&pair.1)) {
            Some(&blocker) => {
                waiting.insert(blocker, i);
            }
            None => roots.push(i),
        }
    }
    let mut done = vec![false; regular.len()];
    for root in roots {
        emit_chain(Some(root), regular, &waiting, &mut done, out);
    }
    for i in 0..regular.len() {
        if !done[i] {
            break_cycle(i, regular, &waiting, &mut done, temps, out);
        }
    }
}

fn emit_chain(
    start: Option<usize>,
    regular: &[&Pair],
    waiting: &HashMap<usize, usize>,
    done: &mut [bool],
    out: &mut Vec<Move>,
) {
    let mut next = start;
    while let Some(i) = next.filter(|&i| !done[i]) {
        done[i] = true;
        out.push(Move {
            from: regular[i].0.clone(),
            to: regular[i].1.clone(),
        });
        next = waiting.get(&i).copied();
    }
}

fn break_cycle<F: Fn(&Path) -> bool>(
    i: usize,
    regular: &[&Pair],
    waiting: &HashMap<usize, usize>,
    done: &mut [bool],
    temps: &mut Temps<F>,
    out: &mut Vec<Move>,
) {
    let temp = temps.pick(&regular[i].0);
    done[i] = true;
    out.push(Move {
        from: regular[i].0.clone(),
        to: temp.clone(),
    });
    emit_chain(waiting.get(&i).copied(), regular, waiting, done, out);
    out.push(Move {
        from: temp,
        to: regular[i].1.clone(),
    });
}

/// Hands out `.<name>.fxtmp-<n>` paths that are free on disk and collide with no name of the batch.
struct Temps<F> {
    taken: HashSet<String>,
    next: u32,
    is_free: F,
}

impl<F: Fn(&Path) -> bool> Temps<F> {
    fn new(renames: &[Pair], is_free: F) -> Self {
        let taken = renames
            .iter()
            .flat_map(|pair| [fold_file_name(&pair.0), fold_file_name(&pair.1)])
            .collect();
        Self {
            taken,
            next: 0,
            is_free,
        }
    }

    fn pick(&mut self, from: &Path) -> PathBuf {
        let name = from.file_name().unwrap_or_default();
        loop {
            let mut temp = OsString::from(".");
            temp.push(name);
            temp.push(format!(".fxtmp-{}", self.next));
            self.next += 1;
            let path = from.with_file_name(&temp);
            if !self.taken.contains(&fold(&temp)) && (self.is_free)(&path) {
                self.taken.insert(fold(&temp));
                return path;
            }
        }
    }
}
