//! Markdown as a UI-agnostic block tree.

mod document;
mod loader;
mod parse;

pub use document::{Alignment, Block, Document, Inline, ListItem, Span};
pub(super) use loader::MarkdownLoader;
