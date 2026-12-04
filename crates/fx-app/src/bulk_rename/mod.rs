//! Bulk rename: a chain of rules turns every selected name into a new one, and the planner checks
//! the result before anything touches the disk. Pure logic; metadata and the recursive scope are read
//! on worker threads by `meta` and `scope`.

mod diff;
mod meta;
mod plan;
mod rule;
mod scope;
mod session;
mod template;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod meta_tests;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod scope_tests;
#[cfg(test)]
mod template_tests;
#[cfg(test)]
mod test_support;

pub use diff::changed_ranges;
pub use meta::MetaLoader;
pub use scope::{DirNames, KindFilter, ScopeWalker};
pub use session::{PreviewTab, Scope, Session};

pub use plan::{Counts, Order, Plan, PlanItem, PlanOptions, Status, plan};
pub use rule::{
    CaseMode, Chain, ChainError, ChainErrorKind, CompiledChain, ExtCase, InsertAt, NumberMode,
    Rule, Step,
};
pub use template::{ApplyError, TOKENS, TemplateError};

use std::collections::HashMap;
use std::path::PathBuf;

/// One entry to rename, captured when the dialog opens or the scope walk finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// A local calendar date and time, as file dates and EXIF dates are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Metadata values a template can use. `None` means the file has no such value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub modified: Option<Stamp>,
    pub created: Option<Stamp>,
    pub exif_date: Option<Stamp>,
    pub camera: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
    pub year: Option<i32>,
}

/// Which metadata groups a chain reads, so the loader reads only those.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetaNeeds {
    pub dates: bool,
    pub exif: bool,
    pub id3: bool,
}

impl MetaNeeds {
    pub fn any(self) -> bool {
        self.dates || self.exif || self.id3
    }
}

/// Metadata read so far, by path. A path missing here is still pending.
pub type MetaCache = HashMap<PathBuf, Meta>;
