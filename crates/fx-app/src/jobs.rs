//! What the transfer queue can run (copies and moves, extraction, compression) and what each one
//! leaves behind when it ends.

use crate::ops::{Notice, Outcome, display_name};
use fx_core::{
    CreateRequest, ErrorOp, ExtractRequest, Request, Summary, Transfer, compress, extract,
};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) enum Work {
    Copy(Request),
    Extract(ExtractRequest),
    Compress(CreateRequest),
    /// Extracts one file into a private folder and then opens it.
    Open(ExtractRequest),
}

/// What to do with the summary of a finished archive job. [`Summary::op`] does not tell them apart.
pub(crate) enum Then {
    Report,
    Extracted { archive: PathBuf },
    Compressed { archive: PathBuf },
    Open { folder: PathBuf, file: PathBuf },
}

pub(crate) enum Finished {
    Apply(Outcome),
    Open(PathBuf),
}

impl Work {
    /// The folders read or written: they decide queueing, and their listings are reloaded.
    pub(crate) fn dirs(&self) -> BTreeSet<PathBuf> {
        let parent = |p: &Path| p.parent().map(PathBuf::from);
        match self {
            Self::Copy(req) => req
                .items
                .iter()
                .flat_map(|i| [parent(&i.src), parent(&i.dst)])
                .flatten()
                .collect(),
            Self::Extract(req) | Self::Open(req) => parent(&req.archive)
                .into_iter()
                .chain([req.dest.clone()])
                .collect(),
            Self::Compress(req) => req
                .sources
                .iter()
                .chain([&req.archive])
                .filter_map(|p| parent(p))
                .collect(),
        }
    }

    pub(crate) fn then(&self) -> Then {
        match self {
            Self::Copy(_) => Then::Report,
            Self::Extract(req) => Then::Extracted {
                archive: req.archive.clone(),
            },
            Self::Compress(req) => Then::Compressed {
                archive: req.archive.clone(),
            },
            Self::Open(req) => Then::Open {
                folder: req.dest.clone(),
                file: req.entries.iter().fold(req.dest.clone(), |p, e| p.join(e)),
            },
        }
    }

    pub(crate) fn start(self, notify: impl Fn() + Send + Sync + 'static) -> Transfer {
        match self {
            Self::Copy(req) => Transfer::start(req, notify),
            Self::Extract(req) | Self::Open(req) => extract(req, notify),
            Self::Compress(req) => compress(req, notify),
        }
    }
}

/// A new folder only this user can read, for files opened out of an archive.
// ponytail: left to the OS's temp cleanup, since the application may still be reading; sweep old ones at startup if they pile up
pub(crate) fn private_temp_dir() -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("fx-open-{}-{n}-{nanos:x}", std::process::id()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    // Not recursive: an existing entry of this name, planted or not, is an error.
    builder.create(&path)?;
    Ok(path)
}

/// "2 errors. First: ..." for a job that did not go through cleanly.
pub(crate) fn error_sentences(s: &Summary) -> Vec<String> {
    let mut out = vec![crate::tn(
        "notice.transfer.errors",
        s.error_count() as u64,
        &[],
    )];
    if !s.kept_sources.is_empty() {
        out.push(crate::tn(
            "notice.transfer.kept",
            s.kept_sources.len() as u64,
            &[],
        ));
    }
    if let Some(e) = s.errors.iter().find(|e| !e.warning) {
        out.push(crate::tr(
            "notice.transfer.first_error",
            &[("error", &e.to_string())],
        ));
    }
    out
}

pub(crate) fn extracted(s: &Summary, label: &str, archive: &Path) -> Notice {
    archive_notice(
        s,
        label,
        archive,
        "notice.extracted",
        "notice.extract_partial",
    )
}

pub(crate) fn compressed(s: &Summary, label: &str, archive: &Path) -> Notice {
    archive_notice(
        s,
        label,
        archive,
        "notice.compressed",
        "notice.compress_partial",
    )
}

fn archive_notice(
    s: &Summary,
    label: &str,
    archive: &Path,
    done: &'static str,
    partial: &'static str,
) -> Notice {
    if s.cancelled {
        return Notice::info(crate::tn(
            "notice.transfer.cancelled",
            s.files,
            &[("label", label)],
        ));
    }
    let name = display_name(archive);
    if s.error_count() > 0 {
        let first = error_sentences(s).join(" ");
        return Notice::error(crate::tr(partial, &[("name", &name), ("first", &first)]));
    }
    let mut text = crate::tr(done, &[("name", &name)]);
    if s.skipped > 0 {
        let skipped = crate::tn("notice.transfer.skipped", s.skipped, &[]);
        text = format!("{text} ({skipped})");
    }
    Notice::info(text)
}

/// A fatal error means the archive was never renamed into place.
pub(crate) fn was_created(s: &Summary) -> bool {
    !s.cancelled && s.errors.iter().all(|e| e.op != ErrorOp::Preflight)
}

/// The file to open, or the report of why there is none (and the private folder removed).
pub(crate) fn opened(s: &Summary, label: &str, folder: &Path, file: PathBuf) -> Finished {
    if !s.cancelled && s.error_count() == 0 && s.skipped == 0 {
        return Finished::Open(file);
    }
    if let Err(err) = fs::remove_dir_all(folder) {
        log::debug!("cannot remove {}: {err}", folder.display());
    }
    let name = display_name(&file);
    let error = s
        .errors
        .first()
        .map(ToString::to_string)
        .unwrap_or_default();
    let notice = if s.cancelled {
        Notice::info(crate::tn(
            "notice.transfer.cancelled",
            s.files,
            &[("label", label)],
        ))
    } else {
        Notice::error(crate::tr(
            "notice.open_failed",
            &[("name", &name), ("error", &error)],
        ))
    };
    Finished::Apply(Outcome {
        notice,
        touched: Vec::new(),
        created: None,
        removed: Vec::new(),
    })
}
