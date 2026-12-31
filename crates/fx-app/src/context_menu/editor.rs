//! The state of the settings page that edits the entries of `settings.toml`.

use super::form::EntryForm;
use super::model::StoredEntry;
use super::problem::Problem;
use crate::settings::Settings;

#[derive(Debug, Default)]
enum Slot {
    #[default]
    Nothing,
    /// Not stored until the form is a valid entry.
    New,
    /// The entry at this index, as it was when the form was filled from it.
    Stored(usize, Box<StoredEntry>),
}

#[derive(Debug, Default)]
pub struct MenuEditor {
    pub form: EntryForm,
    slot: Slot,
}

impl MenuEditor {
    /// The index of the stored entry being edited.
    pub fn selected(&self) -> Option<usize> {
        match self.slot {
            Slot::Stored(index, _) => Some(index),
            _ => None,
        }
    }

    /// Whether the form edits an entry that is not stored yet.
    pub fn is_new(&self) -> bool {
        matches!(self.slot, Slot::New)
    }

    /// Whether the form is in use; false with nothing or a broken entry selected.
    pub fn has_form(&self) -> bool {
        match &self.slot {
            Slot::Nothing => false,
            Slot::New => true,
            Slot::Stored(_, entry) => entry.entry().is_some(),
        }
    }

    /// Why the selected entry, or what the form holds, cannot be used.
    pub fn problem(&self) -> Option<Problem> {
        match &self.slot {
            Slot::Nothing => None,
            Slot::Stored(_, entry) if entry.entry().is_none() => entry.problem(),
            _ => self.form.to_entry().err(),
        }
    }

    pub fn select(&mut self, entries: &[StoredEntry], index: usize) {
        let Some(stored) = entries.get(index) else {
            return;
        };
        self.form = stored.entry().map(EntryForm::from).unwrap_or_default();
        self.slot = Slot::Stored(index, Box::new(stored.clone()));
    }

    /// Starts a new entry.
    pub fn add(&mut self) {
        *self = Self {
            form: EntryForm::default(),
            slot: Slot::New,
        };
    }

    /// Follows the selected entry when the list changed elsewhere, such as by a reload.
    pub fn sync(&mut self, entries: &[StoredEntry]) {
        let Slot::Stored(index, base) = &mut self.slot else {
            return;
        };
        if entries.get(*index) == Some(&**base) {
            return;
        }
        match entries.iter().position(|entry| entry == &**base) {
            Some(moved) => *index = moved,
            None => *self = Self::default(),
        }
    }

    /// Stores the form if it is a valid entry; otherwise `entries` stays as it is.
    pub fn commit(&mut self, entries: &mut Vec<StoredEntry>) {
        self.sync(entries);
        if !self.has_form() {
            return;
        }
        let Ok(entry) = self.form.to_entry() else {
            return;
        };
        let stored = StoredEntry::Valid(entry);
        let index = self.selected().unwrap_or(entries.len());
        match entries.get_mut(index) {
            Some(slot) => slot.clone_from(&stored),
            None => entries.push(stored.clone()),
        }
        self.slot = Slot::Stored(index, Box::new(stored));
    }

    /// Removes the selected entry, or drops the unsaved one.
    pub fn remove(&mut self, entries: &mut Vec<StoredEntry>) {
        self.sync(entries);
        if let Some(index) = self.selected().filter(|&i| i < entries.len()) {
            entries.remove(index);
        }
        *self = Self::default();
    }

    pub fn move_selected(&mut self, settings: &mut Settings, up: bool) {
        self.sync(&settings.context_menu);
        let Slot::Stored(index, _) = &mut self.slot else {
            return;
        };
        if let Some(target) = settings.move_menu_entry(*index, up) {
            *index = target;
        }
    }
}
