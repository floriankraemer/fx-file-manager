//! The planner: turns the items and a compiled chain into the preview and checks every new name before
//! anything touches the disk.

use super::rule::{CompiledChain, Subject, file_name, parent_dir};
use super::template::ApplyError;
use super::{Item, MetaCache, MetaNeeds};
use crate::ops::{NameError, validate_name};
use crate::{t, tr};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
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
    let mut arena = Vec::new();
    let mut counter = 0u64;
    for group in group_by_folder(items) {
        if opts.restart_per_folder {
            counter = 0;
        }
        let folder = Folder {
            items,
            indices: &group.indices,
        };
        let parent = folder.parent_name();
        let mut order = group.indices.clone();
        sort_group(&mut order, items, opts.order, meta);
        for &i in &order {
            outcomes[i] = eval.item(&items[i], &parent, opts, counter);
            counter += u64::from(outcomes[i].1 != Status::Skipped);
        }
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
    fn item(&mut self, item: &Item, parent: &str, opts: &PlanOptions, counter: u64) -> Outcome {
        let name = file_name(&item.path);
        if opts.is_skipped(item) {
            return (name.into_owned(), Status::Skipped);
        }
        let meta = self.needs.any().then(|| self.meta.get(&item.path));
        if meta == Some(None) {
            return (name.into_owned(), Status::Pending);
        }
        let subject = Subject {
            name: &name,
            parent,
            is_dir: item.is_dir,
        };
        let applied = self.chain.apply_to(
            &subject,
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
    fn parent_name(&self) -> Cow<'_, str> {
        file_name(self.dir())
    }

    fn dir(&self) -> &Path {
        parent_dir(&self.items[self.indices[0]].path)
    }

    /// Marks Duplicate (two items end up with the same folded name, or one takes the name of an item that
    /// stays) and Exists (the target is taken on disk by something that is not being renamed away).
    fn resolve_clashes(
        &self,
        outcomes: &mut [Outcome],
        arena: &mut Vec<u8>,
        exists: &impl Fn(&Path) -> bool,
    ) {
        arena.clear();
        let (finals, sources) = self.fold_names(outcomes, arena);
        let arena: &[u8] = arena;
        let claims = Claims::new(arena, &finals, &sources);
        let mut probe = TargetProbe::new(self.dir());
        for (k, &i) in self.indices.iter().enumerate() {
            if outcomes[i].1 != Status::Ok {
                continue;
            }
            let target = &arena[finals[k].clone()];
            let claim = claims.of(target);
            let moved = target != &arena[sources[k].clone()] && !claim.vacated;
            outcomes[i].1 = if claim.kept > 1 {
                Status::Duplicate
            } else if moved && exists(&probe.path(&outcomes[i].0)) {
                Status::Exists
            } else {
                Status::Ok
            };
        }
    }

    /// Where each item's final name and, if it is renamed, its current name sit in `arena`.
    fn fold_names(
        &self,
        outcomes: &[Outcome],
        arena: &mut Vec<u8>,
    ) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        let mut finals = Vec::with_capacity(self.indices.len());
        let mut sources = Vec::with_capacity(self.indices.len());
        for &i in self.indices {
            let (to_name, status) = &outcomes[i];
            let renamed = *status == Status::Ok;
            let original = (!status.is_settled()).then(|| file_name(&self.items[i].path));
            let kept = match &original {
                Some(name) if !renamed => &**name,
                _ => to_name.as_str(),
            };
            finals.push(fold_into(arena, kept));
            sources.push(
                original
                    .filter(|_| renamed)
                    .map_or(0..0, |name| fold_into(arena, &name)),
            );
        }
        (finals, sources)
    }
}

/// One text buffer reused for every target of a folder, so asking the disk costs no allocation here.
/// A folder whose path is not valid Unicode falls back to `join`.
struct TargetProbe<'a> {
    dir: &'a Path,
    text: Option<(String, usize)>,
}

impl<'a> TargetProbe<'a> {
    fn new(dir: &'a Path) -> Self {
        let text = dir.to_str().map(|dir| {
            let mut buf = dir.to_owned();
            if !buf.is_empty() && !buf.ends_with(std::path::is_separator) {
                buf.push(std::path::MAIN_SEPARATOR);
            }
            let base = buf.len();
            (buf, base)
        });
        Self { dir, text }
    }

    fn path(&mut self, name: &str) -> Cow<'_, Path> {
        let Some((buf, base)) = &mut self.text else {
            return Cow::Owned(self.dir.join(name));
        };
        buf.truncate(*base);
        buf.push_str(name);
        Cow::Borrowed(Path::new(buf.as_str()))
    }
}

#[derive(Default)]
struct Claim {
    /// Items that end up with this folded name.
    kept: u32,
    /// An item that is renamed away from this name.
    vacated: bool,
}

/// Multiplicative hash for short names. The keys are the user's own file names, so SipHash's flooding
/// resistance buys nothing here.
#[derive(Default)]
struct NameHasher(u64);

impl Hasher for NameHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word))
                .wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// One table for both questions asked of a target name, so each item costs a single hash lookup.
struct Claims<'a>(HashMap<&'a [u8], Claim, BuildHasherDefault<NameHasher>>);

impl<'a> Claims<'a> {
    fn new(arena: &'a [u8], finals: &[Range<usize>], sources: &[Range<usize>]) -> Self {
        let mut table = HashMap::with_capacity_and_hasher(
            finals.len() + sources.len(),
            BuildHasherDefault::default(),
        );
        for range in finals {
            table
                .entry(&arena[range.clone()])
                .or_insert_with(Claim::default)
                .kept += 1;
        }
        for range in sources.iter().filter(|r| !r.is_empty()) {
            table
                .entry(&arena[range.clone()])
                .or_insert_with(Claim::default)
                .vacated = true;
        }
        Self(table)
    }

    fn of(&self, name: &[u8]) -> &Claim {
        &self.0[name]
    }
}

/// Appends the Unicode-lowercased `text` to `arena` and returns where it went.
fn fold_into(arena: &mut Vec<u8>, text: &str) -> Range<usize> {
    let start = arena.len();
    if text.is_ascii() {
        arena.extend_from_slice(text.as_bytes());
        arena[start..].make_ascii_lowercase();
    } else {
        let mut buf = [0u8; 4];
        for c in text.chars().flat_map(char::to_lowercase) {
            arena.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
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
        let dir = parent_dir(&item.path);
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
