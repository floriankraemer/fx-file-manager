//! One recursive search of a tab: its worker, the generation that keeps stale results out, and the result view.

mod engines;
mod slot;
mod view;
mod worker;

pub use engines::EngineInfo;
pub(crate) use engines::EngineProbe;
pub(crate) use slot::SearchSlot;
pub(crate) use view::SearchEvent;
pub use view::{EngineUsed, SearchStatus, SearchView};
pub(crate) use worker::{SearchRequest, SearchRunner};
