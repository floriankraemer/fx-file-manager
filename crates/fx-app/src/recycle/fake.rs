//! A trash that lives in a folder of its own and stamps items with a clock the test controls.

use super::{TrashBackend, TrashRef, Trashed, resolve};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub(crate) struct FakeTrash {
    bin: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    items: Vec<TrashRef>,
    now: i64,
    next_id: usize,
}

impl FakeTrash {
    pub(crate) fn new(bin: &Path) -> Self {
        Self {
            bin: bin.to_path_buf(),
            state: Mutex::new(State {
                now: 1_000,
                ..State::default()
            }),
        }
    }

    pub(crate) fn tick(&self) {
        self.state.lock().unwrap().now += 1;
    }

    pub(crate) fn len(&self) -> usize {
        self.state.lock().unwrap().items.len()
    }

    fn put(&self, path: &Path) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        let id = self.bin.join(format!("item{}", state.next_id));
        fs::rename(path, &id)?;
        state.next_id += 1;
        let deleted_at = state.now;
        state.items.push(TrashRef {
            original: path.to_path_buf(),
            id: OsString::from(id),
            deleted_at,
        });
        Ok(())
    }
}

impl TrashBackend for FakeTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>> {
        let results: Vec<io::Result<()>> = paths.iter().map(|path| self.put(path)).collect();
        let listing = self.state.lock().unwrap().items.clone();
        let mut resolved = resolve(paths, listing, 0).into_iter();
        results
            .into_iter()
            .zip(&mut resolved)
            .map(|(result, trashed)| result.map(|()| trashed))
            .collect()
    }

    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>> {
        items
            .iter()
            .map(|item| {
                if fs::symlink_metadata(&item.original).is_ok() {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                fs::rename(&item.id, &item.original)?;
                self.state.lock().unwrap().items.retain(|held| held != item);
                Ok(())
            })
            .collect()
    }
}
