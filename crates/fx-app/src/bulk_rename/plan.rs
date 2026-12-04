//! The planner: turns the items and a compiled chain into the preview and checks every new name before
//! anything touches the disk.

use super::rule::{CompiledChain, file_name};
use super::template::ApplyError;
use super::{Item, MetaCache, MetaNeeds};
use crate::ops::{NameError, validate_name};
use crate::{t, tr};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Unchanged,
    /// Unticked in the preview: keeps its name and does not advance the counter.
    Skipped,
    Ok,
    /// Metadata the chain needs is not loaded yet.
    Pending,
    Invalid(NameError),
    Duplicate,
    Exists,
    MissingToken(String),
    BadPattern,
}

impl Status {
    /// The item keeps the name in §to_name§ without a problem.
    fn is_settled(&self) -> bool {
        matches!(self, Self::Unchanged | Self::Skipped)
    }

    pub fn is_problem(&self) -> bool {
        !self.is_settled() && *self != Self::Ok
    }

    /// A new name was produced, whether or not it can be used.
    pub fn is_changed(&self) -> bool {
        matches!(
            self,
            Self::Ok | Self::Invalid(_) | Self::Duplicate | Self::Exists
        )
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Unchanged => t("bulk_rename.status.unchanged").to_owned(),
            Self::Skipped => t("bulk_rename.status.skipped").to_owned(),
            Self::Ok => t("bulk_rename.status.ok").to_owned(),
            Self::Pending => t("bulk_rename.status.pending").to_owned(),
            Self::Invalid(err) => err.to_string(),
            Self::Duplicate => t("bulk_rename.status.duplicate").to_owned(),
            Self::Exists => t("bulk_rename.status.exists").to_owned(),
            Self::MissingToken(token) => {
                tr("bulk_rename.status.missing_token", &[("token", token)])
            }
            Self::BadPattern => t("bulk_rename.status.bad_pattern").to_owned(),
        };
        f.write_str(&text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanItem {
    pub from: PathBuf,
    pub to_name: String,
    pub status: Status,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    /// Items with [`Status::is_changed`].
    pub changed: usize,
    pub problems: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub items: Vec<PlanItem>,
}

impl Plan {
    /// Every ticked item marked invalid, for a chain that failed to compile.
    pub fn bad_pattern(items: &[Item], opts: &PlanOptions) -> Self {
        let items = items
            .iter()
            .map(|item| PlanItem {
                from: item.path.clone(),
                to_name: file_name(&item.path).into_owned(),
                status: if opts.is_skipped(item) {
                    Status::Skipped
                } else {
                    Status::BadPattern
                },
            })
            .collect();
        Self { items }
    }

    /// At least one rename and no ticked item with a problem.
    pub fn ready(&self) -> bool {
        let any_ok = self.items.iter().any(|i| i.status == Status::Ok);
        any_ok && !self.items.iter().any(|i| i.status.is_problem())
    }

    pub fn counts(&self) -> Counts {
        let mut counts = Counts {
            all: self.items.len(),
            ..Counts::default()
        };
        for item in &self.items {
            counts.changed += usize::from(item.status.is_changed());
            counts.problems += usize::from(item.status.is_problem());
        }
        counts
    }

    /// The renames to run: only items that are [`Status::Ok`].
    pub fn renames(&self) -> Vec<(PathBuf, PathBuf)> {
        self.items
            .iter()
            .filter(|i| i.status == Status::Ok)
            .map(|i| (i.from.clone(), i.from.with_file_name(&i.to_name)))
            .collect()
    }
}

/// Counter order inside each folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    AsListed,
    Name,
    /// Date taken (EXIF), else the modified date.
    Date,
}

impl Order {
    /// The metadata the order reads, to be loaded even when the chain needs none.
    pub fn needs(self) -> MetaNeeds {
        MetaNeeds {
            dates: self == Self::Date,
            exif: self == Self::Date,
            id3: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlanOptions {
    pub order: Order,
    pub restart_per_folder: bool,
    pub skipped: HashSet<PathBuf>,
}

impl PlanOptions {
    fn is_skipped(&self, item: &Item) -> bool {
        !self.skipped.is_empty() && self.skipped.contains(&item.path)
    }
}

type Outcome = (String, Status);

/// Plans every item. Counters run over the folders depth first and, inside a folder, in `opts.order`;
/// `exists` is asked only for targets that changed and are not themselves being renamed away.
/// Names clash case-insensitively so the preview holds on every platform.
pub fn plan(
    items: &[Item],
    chain: &CompiledChain,
    opts: &PlanOptions,
    meta: &MetaCache,
    exists: impl Fn(&Path) -> bool,
) -> Plan {
    let mut eval = Evaluator {
        chain,
        meta,
        needs: chain.needs(),
        buf: String::new(),
        scratch: String::new(),
    };
    let mut outcomes: Vec<Outcome> = vec![(String::new(), Status::Unchanged); items.len()];
    let mut arena = String::new();
    let mut counter = 0u64;
    for group in group_by_folder(items) {
        if opts.restart_per_folder {
            counter = 0;
        }
        let mut order = group.indices.clone();
        sort_group(&mut order, items, opts.order, meta);
        for &i in &order {
            outcomes[i] = eval.item(&items[i], opts, counter);
            counter += u64::from(outcomes[i].1 != Status::Skipped);
        }
        let folder = Folder {
            items,
            indices: &group.indices,
        };
        folder.resolve_clashes(&mut outcomes, &mut arena, &exists);
    }
    let items = items
        .iter()
        .zip(outcomes)
        .map(|(item, (to_name, status))| PlanItem {
            from: item.path.clone(),
            to_name,
            status,
        })
        .collect();
    Plan { items }
}

struct Evaluator<'a> {
    chain: &'a CompiledChain,
    meta: &'a MetaCache,
    needs: MetaNeeds,
    buf: String,
    scratch: String,
}

impl Evaluator<'_> {
    fn item(&mut self, item: &Item, opts: &PlanOptions, counter: u64) -> Outcome {
        let name = file_name(&item.path);
        if opts.is_skipped(item) {
            return (name.into_owned(), Status::Skipped);
        }
        let meta = self.needs.any().then(|| self.meta.get(&item.path));
        if meta == Some(None) {
            return (name.into_owned(), Status::Pending);
        }
        let applied = self.chain.apply_with(
            item,
            counter,
            meta.flatten(),
            &mut self.buf,
            &mut self.scratch,
        );
        match applied {
            Err(ApplyError::MissingToken(token)) => {
                (name.into_owned(), Status::MissingToken(token))
            }
            Ok(()) => self.checked(name),
        }
    }

    fn checked(&self, name: Cow<'_, str>) -> Outcome {
        if self.buf == name {
            return (name.into_owned(), Status::Unchanged);
        }
        match validate_name(&self.buf) {
            Ok(()) => (self.buf.clone(), Status::Ok),
            Err(err) => (self.buf.clone(), Status::Invalid(err)),
        }
    }
}

struct Folder<'a> {
    items: &'a [Item],
    indices: &'a [usize],
}

impl Folder<'_> {
    fn dir(&self) -> &Path {
        self.items[self.indices[0]]
            .path
            .parent()
            .unwrap_or(Path::new(""))
    }

    /// Marks Duplicate (two items end up with the same folded name, or one takes the name of an item that
    /// stays) and Exists (the target is taken on disk by something that is not being renamed away).
    fn resolve_clashes(
        &self,
        outcomes: &mut [Outcome],
        arena: &mut String,
        exists: &impl Fn(&Path) -> bool,
    ) {
        arena.clear();
        let mut finals = Vec::with_capacity(self.indices.len());
        let mut sources = Vec::with_capacity(self.indices.len());
        for &i in self.indices {
            let (to_name, status) = &outcomes[i];
            let original = file_name(&self.items[i].path);
            let renamed = *status == Status::Ok;
            let kept = if renamed || status.is_settled() {
                to_name
            } else {
                &*original
            };
            finals.push(fold_into(arena, kept));
            sources.push(if renamed {
                fold_into(arena, &original)
            } else {
                0..0
            });
        }
        let arena: &str = arena;
        let mut count: HashMap<&str, u32> = HashMap::with_capacity(finals.len());
        for range in &finals {
            *count.entry(&arena[range.clone()]).or_default() += 1;
        }
        let renamed: HashSet<&str> = sources
            .iter()
            .filter(|r| !r.is_empty())
            .map(|r| &arena[r.clone()])
            .collect();
        for (k, &i) in self.indices.iter().enumerate() {
            if outcomes[i].1 != Status::Ok {
                continue;
            }
            let target = &arena[finals[k].clone()];
            let source = &arena[sources[k].clone()];
            outcomes[i].1 = if count[target] > 1 {
                Status::Duplicate
            } else if target != source
                && !renamed.contains(target)
                && exists(&self.dir().join(&outcomes[i].0))
            {
                Status::Exists
            } else {
                Status::Ok
            };
        }
    }
}

/// Appends the Unicode-lowercased `text` to `arena` and returns where it went.
fn fold_into(arena: &mut String, text: &str) -> Range<usize> {
    let start = arena.len();
    if text.is_ascii() {
        arena.extend(text.bytes().map(|b| char::from(b.to_ascii_lowercase())));
    } else {
        arena.extend(text.chars().flat_map(char::to_lowercase));
    }
    start..arena.len()
}

struct Group {
    indices: Vec<usize>,
}

/// Items by containing folder, folders in depth-first path order. Consecutive items of one folder, the
/// usual case, skip the hash lookup.
fn group_by_folder(items: &[Item]) -> Vec<Group> {
    let mut groups: Vec<(&Path, Group)> = Vec::new();
    let mut slots: HashMap<&Path, usize> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        let dir = item.path.parent().unwrap_or(Path::new(""));
        if let Some(last) = groups.last_mut().filter(|(d, _)| *d == dir) {
            last.1.indices.push(i);
            continue;
        }
        let next = groups.len();
        let slot = *slots.entry(dir).or_insert(next);
        if slot == next {
            groups.push((
                dir,
                Group {
                    indices: Vec::new(),
                },
            ));
        }
        groups[slot].1.indices.push(i);
    }
    groups.sort_by(|a, b| a.0.cmp(b.0));
    groups.into_iter().map(|(_, g)| g).collect()
}

fn sort_group(indices: &mut [usize], items: &[Item], order: Order, meta: &MetaCache) {
    match order {
        Order::AsListed => {}
        Order::Name => indices
            .sort_by(|&a, &b| fx_core::natural_cmp(name_bytes(&items[a]), name_bytes(&items[b]))),
        Order::Date => indices
            .sort_by_cached_key(|&i| meta.get(&items[i].path).map(|m| m.exif_date.or(m.modified))),
    }
}

fn name_bytes(item: &Item) -> &[u8] {
    item.path
        .file_name()
        .map_or(&[], |name| name.as_encoded_bytes())
}
