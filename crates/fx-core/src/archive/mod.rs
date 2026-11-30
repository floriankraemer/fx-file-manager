//! Archives as read-only folders.

mod format;
mod index;
mod meter;
mod names;
mod source;
mod time;

pub use format::{Format, split};
pub(crate) use index::fill;
pub use meter::Limits;
