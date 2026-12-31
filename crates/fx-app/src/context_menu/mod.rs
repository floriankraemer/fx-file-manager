//! Custom context menu entries declared by the user; see issue #55 and `docs/settings.md`.

mod editor;
mod expand;
mod form;
mod load;
mod matching;
mod model;
mod placeholders;
mod problem;
mod run;
#[cfg(test)]
mod tests;

pub use editor::MenuEditor;
pub use expand::{Invocation, expand};
pub use form::EntryForm;
pub(crate) use load::ContextMenu;
pub use load::{LoadedEntry, Warning};
pub use matching::{MenuNode, Selection, entries_for, menu_tree};
pub(crate) use model::deserialize_entries;
pub use model::{
    Count, DEFAULT_MENU_ICON, Kind, MENU_ICONS, MenuEntry, MenuMatch, Os, StoredEntry,
};
pub use problem::Problem;
pub(crate) use run::run;
#[cfg(test)]
use run::{is_batch, is_unc};
