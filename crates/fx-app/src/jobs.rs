//! What the transfer queue can run (copies and moves, extraction, compression) and what each one
//! leaves behind when it ends.

use crate::ops::{Notice, Outcome, display_name};
use crate::remote_paths::path_of;
use crate::temp;
use fx_core::{
    CreateRequest, ErrorOp, ExtractRequest, RemoteRequest, Request, Summary, Transfer, compress,
    extract,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) enum Work {
    Copy(Request),
    /// A copy or move in which a side is on a server.
    Remote(RemoteRequest),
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
            Self::Remote(req) => req
                .items
                .iter()
                .flat_map(|i| [i.src.location(), i.dst.location()])
                .filter_map(|location| parent(&path_of(location)))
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
            Self::Copy(_) | Self::Remote(_) => Then::Report,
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
            Self::Remote(req) => Transfer::start_remote(req, notify),
            Self::Extract(req) | Self::Open(req) => extract(req, notify),
            Self::Compress(req) => compress(req, notify),
        }
    }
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
        // Edits would never reach the archive: better the application refuses to save.
        if let Err(err) = temp::set_read_only(&file, true) {
            log::warn!("cannot protect {}: {err}", file.display());
        }
        return Finished::Open(file);
    }
    temp::remove(folder);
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
        selected: Vec::new(),
        removed: Vec::new(),
        undo: None,
    })
}
