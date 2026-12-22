//! Hardlink groups: the first name of a multiply-linked file is copied, the others link to it.

use super::lock;
use crate::copy::progress::{Shared, cancelled};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// The first destination of each multiply-linked source file, keyed by (device, inode). A name that
/// arrives while the first is still being copied waits for it, so a group is never copied twice.
#[derive(Default)]
pub(super) struct LinkGroups {
    slots: Mutex<HashMap<(u64, u64), LinkSlot>>,
    changed: Condvar,
}

enum LinkSlot {
    Copying,
    Done(PathBuf),
}

pub(super) enum Claim<'a> {
    /// The group's first copy is finished: link to it.
    Existing(PathBuf),
    /// This worker copies the data and then calls [`LinkLeader::finish`].
    Leader(LinkLeader<'a>),
}

/// Held while the first name of a group is copied. Dropped without `finish` (error, skip, cancel), it
/// frees the group so the next waiting name becomes the one to copy.
pub(super) struct LinkLeader<'a> {
    groups: &'a LinkGroups,
    key: (u64, u64),
    done: bool,
}

impl LinkLeader<'_> {
    pub(super) fn finish(mut self, dst: PathBuf) {
        lock(&self.groups.slots).insert(self.key, LinkSlot::Done(dst));
        self.done = true;
        self.groups.changed.notify_all();
    }
}

impl Drop for LinkLeader<'_> {
    fn drop(&mut self) {
        if !self.done {
            lock(&self.groups.slots).remove(&self.key);
            self.groups.changed.notify_all();
        }
    }
}

impl LinkGroups {
    pub(super) fn claim(&self, key: (u64, u64), sh: &Shared) -> io::Result<Claim<'_>> {
        let mut slots = lock(&self.slots);
        while matches!(slots.get(&key), Some(LinkSlot::Copying)) {
            if sh.is_cancelled() {
                return Err(cancelled());
            }
            slots = self
                .changed
                .wait_timeout(slots, Duration::from_millis(50))
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        if let Some(LinkSlot::Done(path)) = slots.get(&key) {
            return Ok(Claim::Existing(path.clone()));
        }
        slots.insert(key, LinkSlot::Copying);
        Ok(Claim::Leader(LinkLeader {
            groups: self,
            key,
            done: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leader<'a>(groups: &'a LinkGroups, sh: &Shared) -> LinkLeader<'a> {
        match groups.claim((1, 2), sh).unwrap() {
            Claim::Leader(leader) => leader,
            Claim::Existing(path) => panic!("already copied to {}", path.display()),
        }
    }

    #[test]
    fn later_names_link_to_the_finished_copy() {
        let (groups, sh) = (LinkGroups::default(), Shared::new(Box::new(|| {})));
        let first = leader(&groups, &sh);
        std::thread::scope(|scope| {
            let second = scope.spawn(|| match groups.claim((1, 2), &sh).unwrap() {
                Claim::Existing(path) => path,
                Claim::Leader(_) => panic!("the group was copied twice"),
            });
            first.finish(PathBuf::from("first"));
            assert_eq!(second.join().unwrap(), PathBuf::from("first"));
        });
    }

    #[test]
    fn an_abandoned_copy_hands_over_the_lead() {
        let (groups, sh) = (LinkGroups::default(), Shared::new(Box::new(|| {})));
        drop(leader(&groups, &sh));
        leader(&groups, &sh).finish(PathBuf::from("second"));
    }

    #[test]
    fn cancel_ends_the_wait_for_the_first_copy() {
        let (groups, sh) = (LinkGroups::default(), Shared::new(Box::new(|| {})));
        let _first = leader(&groups, &sh);
        sh.cancel();
        let waited = groups.claim((1, 2), &sh);
        assert!(waited.is_err_and(|e| crate::copy::progress::is_cancelled(&e)));
    }
}
