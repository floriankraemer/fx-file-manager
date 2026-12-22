//! Recursive search behind one engine interface: the live walk, and later external indexes.
//! No UI.

mod engine;
pub mod engines;
mod filter;
mod hidden;
mod query;
mod registry;
#[cfg(feature = "testing")]
pub mod testing;
mod types;

pub use engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchProgress,
    SearchRequest,
};
pub use engines::walk::{WalkEngine, search};
pub use filter::{BATCH_SIZE, HitFilter};
pub use query::{GlobScope, SearchOptions, SearchQuery};
pub use registry::{EngineRegistry, FallbackReason, SearchConfig, Selection};
pub use types::{Hit, SearchEvent, UnreadableFolder};
