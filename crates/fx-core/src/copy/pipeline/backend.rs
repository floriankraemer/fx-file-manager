//! What the OS copy backend receives from the pipeline and hands back for one file.

use super::errors::{Fallback, fallback_of};
use crate::copy::plan::{CopyPlan, Method, MethodCache};
use crate::copy::progress::{Progress, Shared};
use crate::volume::FsCaps;
use std::io;
use std::path::Path;

/// What the OS backend needs to copy one file.
pub(crate) struct FileCtx<'a> {
    pub(crate) plan: &'a CopyPlan,
    pub(crate) cache: &'a MethodCache,
    pub(crate) shared: &'a Shared,
    /// Destination capabilities: steps the filesystem cannot store are skipped up front.
    pub(crate) caps: FsCaps,
    /// fsync each file (macOS, Windows, portable); Linux flushes with one `syncfs` at the barrier instead.
    pub(crate) durable: bool,
    /// The source and destination volumes, for the log.
    pub(crate) pair: &'a str,
}

impl FileCtx<'_> {
    /// A failed `method`: true when the chain should go on with the next one. An error that rules
    /// the method out for the whole volume pair disables it, and logs that once per job.
    pub(crate) fn fall_back(&self, method: Method, e: &io::Error, at: &Path) -> bool {
        match fallback_of(e) {
            Some(Fallback::Pair) => {
                if self.cache.disable(method) {
                    self.log_disabled(method, e, at);
                }
                true
            }
            Some(Fallback::File) => {
                log::debug!("{} skipped for {}: {e}", method.name(), at.display());
                true
            }
            None => false,
        }
    }

    /// An errno from the kernel is the expected way a method says no; anything else is a surprise.
    fn log_disabled(&self, method: Method, e: &io::Error, at: &Path) {
        let level = if e.raw_os_error().is_some() {
            log::Level::Info
        } else {
            log::Level::Warn
        };
        log::log!(
            level,
            "copy method {} disabled for {}: {e} (os error {:?}), first seen at {}",
            method.name(),
            self.pair,
            e.raw_os_error(),
            at.display()
        );
    }

    /// Counts bytes as they are copied and takes them back if the attempt fails.
    pub(crate) fn meter(&self) -> Meter<'_> {
        Meter {
            progress: &self.shared.progress,
            added: 0,
        }
    }
}

pub(crate) struct Meter<'a> {
    progress: &'a Progress,
    added: u64,
}

impl Meter<'_> {
    pub(crate) fn add(&mut self, n: u64) {
        self.added += n;
        Progress::add(&self.progress.bytes_done, n);
    }

    /// Takes over the count of another meter whose bytes are already in the progress.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn adopt(&mut self, other: Meter<'_>) {
        self.added += other.added;
    }

    /// Forgets the bytes of an attempt that will be redone or abandoned.
    pub(crate) fn rollback(&mut self) {
        Progress::sub(&self.progress.bytes_done, self.added);
        self.added = 0;
    }
}

/// A finished file copy. Warnings are metadata steps that failed after the content was copied.
#[derive(Debug, Default)]
pub(crate) struct Copied {
    pub(crate) cloned: bool,
    pub(crate) warnings: Vec<io::Error>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copy::plan::{Durability, Schedule};
    use crate::volume::FsKind;

    fn with_ctx(test: impl FnOnce(&FileCtx<'_>)) {
        let plan = CopyPlan {
            workers: 1,
            schedule: Schedule::Streaming,
            methods: &[Method::ReadWrite],
            buf_size: 4096,
            large_file: 1,
            uncached_from: None,
            durability: Durability::None,
            experiment: None,
            verify: false,
        };
        let cache = MethodCache::default();
        let shared = Shared::new(Box::new(|| {}));
        test(&FileCtx {
            plan: &plan,
            cache: &cache,
            shared: &shared,
            caps: FsCaps::for_fs(FsKind::Ext4),
            durable: false,
            pair: "a -> b",
        });
    }

    #[test]
    fn only_errors_about_the_pair_disable_a_method() {
        with_ctx(|ctx| {
            let fails = |kind: io::ErrorKind| {
                ctx.fall_back(Method::ReadWrite, &kind.into(), Path::new("f"))
            };
            assert!(!fails(io::ErrorKind::NotFound));
            assert!(fails(io::ErrorKind::InvalidInput));
            assert!(ctx.cache.disable(Method::ReadWrite), "disabled too early");
        });
        with_ctx(|ctx| {
            let unsupported = io::ErrorKind::Unsupported.into();
            assert!(ctx.fall_back(Method::ReadWrite, &unsupported, Path::new("f")));
            assert!(ctx.fall_back(Method::ReadWrite, &unsupported, Path::new("g")));
            assert!(!ctx.cache.disable(Method::ReadWrite), "still enabled");
        });
    }

    #[test]
    fn a_rolled_back_meter_takes_back_adopted_bytes_too() {
        with_ctx(|ctx| {
            let done = || ctx.shared.snapshot().bytes_done;
            let (mut meter, mut other) = (ctx.meter(), ctx.meter());
            meter.add(3);
            other.add(4);
            meter.adopt(other);
            assert_eq!(done(), 7);
            meter.rollback();
            meter.rollback();
            assert_eq!(done(), 0);
        });
    }
}
