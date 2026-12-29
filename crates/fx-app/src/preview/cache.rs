//! A small LRU of finished previews, so stepping back to a file is instant.

use super::{Preview, PreviewMode};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

const CAPACITY: usize = 8;

/// What a cached preview is valid for: the same file in the same state, shown the same way.
#[derive(Clone, PartialEq, Eq)]
pub struct CacheKey {
    pub path: PathBuf,
    pub mode: PreviewMode,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

#[derive(Default)]
pub struct PreviewCache {
    /// Most recently used first.
    entries: VecDeque<(CacheKey, Arc<Preview>)>,
}

impl PreviewCache {
    pub fn get(&mut self, key: &CacheKey) -> Option<Arc<Preview>> {
        let index = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(index)?;
        let preview = Arc::clone(&entry.1);
        self.entries.push_front(entry);
        Some(preview)
    }

    pub fn insert(&mut self, key: CacheKey, preview: Arc<Preview>) {
        self.forget(&key);
        self.entries.push_front((key, preview));
        self.entries.truncate(CAPACITY);
    }

    /// Drops older states of the same file in the same mode.
    fn forget(&mut self, key: &CacheKey) {
        self.entries
            .retain(|(k, _)| k.path != key.path || k.mode != key.mode);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: usize) -> CacheKey {
        CacheKey {
            path: PathBuf::from(format!("f{n}")),
            mode: PreviewMode::Rendered,
            modified: None,
            size: 1,
        }
    }

    fn preview() -> Arc<Preview> {
        Arc::new(Preview::Binary { size: 1 })
    }

    #[test]
    fn holds_at_most_capacity_and_evicts_the_least_recently_used() {
        let mut cache = PreviewCache::default();
        for n in 0..CAPACITY {
            cache.insert(key(n), preview());
        }
        assert!(cache.get(&key(0)).is_some());
        cache.insert(key(CAPACITY), preview());
        assert_eq!(cache.entries.len(), CAPACITY);
        assert!(cache.get(&key(1)).is_none(), "oldest untouched entry goes");
        assert!(cache.get(&key(0)).is_some(), "recently used entry stays");
    }

    #[test]
    fn a_changed_file_replaces_its_older_state() {
        let mut cache = PreviewCache::default();
        cache.insert(key(1), preview());
        let newer = CacheKey { size: 2, ..key(1) };
        cache.insert(newer.clone(), preview());
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.get(&key(1)).is_none());
        assert!(cache.get(&newer).is_some());
    }
}
