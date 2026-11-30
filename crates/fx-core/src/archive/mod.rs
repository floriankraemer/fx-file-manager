//! Archives as read-only folders (listing, extraction).

mod destination;
mod extract;
mod format;
mod index;
mod job;
mod meter;
mod names;
mod source;
mod time;

pub use extract::{ExtractRequest, extract};
pub use format::{Format, split};
pub(crate) use index::fill;
pub use meter::Limits;
