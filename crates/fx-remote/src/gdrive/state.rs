//! One signed-in Drive connection: the API handle plus a short-lived cache of folder contents.

use super::api::{Api, http_client};
use super::auth::Credentials;
use super::model::Item;
use crate::runtime::RemoteRuntime;
use fx_core::FsResult;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::OnceCell;

/// Folder contents served from memory for path lookups; a listing always asks Drive again.
const CACHE_TTL: Duration = Duration::from_secs(30);

struct CachedFolder {
    fetched: Instant,
    items: Vec<Item>,
}

pub(super) struct Session {
    pub rt: &'static RemoteRuntime,
    pub api: Api,
    /// Drive's real id of My Drive's root, which only the alias `root` is known by at first.
    pub my_drive_id: OnceCell<String>,
    folders: Mutex<HashMap<String, CachedFolder>>,
}

impl Session {
    pub fn new(rt: &'static RemoteRuntime, credentials: Credentials) -> FsResult<Self> {
        Ok(Self {
            rt,
            api: Api::new(http_client()?, credentials),
            my_drive_id: OnceCell::new(),
            folders: Mutex::new(HashMap::new()),
        })
    }

    pub fn block<T>(&self, future: impl Future<Output = T>) -> T {
        block(self.rt, future)
    }

    pub fn cached_children(&self, id: &str) -> Option<Vec<Item>> {
        let folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = folders
            .get(id)
            .filter(|f| f.fetched.elapsed() < CACHE_TTL)?;
        Some(folder.items.clone())
    }

    pub fn store_children(&self, id: &str, items: &[Item]) {
        let folder = CachedFolder {
            fetched: Instant::now(),
            items: items.to_vec(),
        };
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        folders.insert(id.to_owned(), folder);
    }

    pub fn invalidate(&self, id: &str) {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        folders.remove(id);
    }
}

/// Runs `future` to completion on the remote runtime, also when called from one of its own workers,
/// where a plain `block_on` would panic.
pub(super) fn block<T>(rt: &RemoteRuntime, future: impl Future<Output = T>) -> T {
    match Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => rt.block_on(future),
    }
}
