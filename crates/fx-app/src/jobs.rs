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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::NoticeKind;
    use fx_core::{
        ArchiveFormat, ArchiveLimits, ConflictPolicy, CopyError, Endpoint, Level, Op, Overrides,
        RemoteItem,
    };
    use std::io;
    use std::sync::Arc;
    use std::time::Duration;

    fn summary() -> Summary {
        Summary {
            op: Op::Copy,
            items: 1,
            items_done: 1,
            files: 1,
            bytes: 0,
            cloned: 0,
            skipped: 0,
            errors: Arc::new(Vec::new()),
            cancelled: false,
            kept_sources: Vec::new(),
            completed: Vec::new(),
            plans: Vec::new(),
            elapsed: Duration::ZERO,
        }
    }

    fn failed(op: ErrorOp) -> Summary {
        let error = CopyError {
            path: PathBuf::from("bad.txt"),
            op,
            kind: io::ErrorKind::Other,
            os_code: None,
            message: "boom".to_owned(),
            warning: false,
        };
        Summary {
            errors: Arc::new(vec![error]),
            kept_sources: vec![PathBuf::from("bad.txt")],
            ..summary()
        }
    }

    fn set<const N: usize>(dirs: [&Path; N]) -> BTreeSet<PathBuf> {
        dirs.into_iter().map(Path::to_path_buf).collect()
    }

    #[test]
    fn every_job_names_the_folders_it_touches() {
        let root = std::env::temp_dir();
        let (a, b) = (root.join("a"), root.join("b"));
        let remote = Work::Remote(RemoteRequest {
            items: vec![RemoteItem {
                src: Endpoint::local(&a.join("f")).unwrap(),
                dst: Endpoint::local(&b.join("f")).unwrap(),
            }],
            op: Op::Copy,
            policy: ConflictPolicy::Ask,
            workers: 1,
        });
        assert_eq!(remote.dirs(), set([&a, &b]));
        assert!(matches!(remote.then(), Then::Report));
        let copy = Work::Copy(Request {
            items: Vec::new(),
            op: Op::Copy,
            policy: ConflictPolicy::Ask,
            overrides: Overrides::default(),
        });
        assert_eq!(copy.dirs(), set([]));
    }

    fn unpack(archive: PathBuf, dest: PathBuf) -> ExtractRequest {
        ExtractRequest {
            archive,
            base: PathBuf::new(),
            entries: vec![PathBuf::from("in"), PathBuf::from("f.txt")],
            dest,
            folder: None,
            limits: ArchiveLimits::default(),
        }
    }

    #[test]
    fn archive_jobs_name_their_folders_and_what_follows_them() {
        let root = std::env::temp_dir();
        let (a, b) = (root.join("a"), root.join("b"));
        let zip = a.join("x.zip");

        let extract_job = Work::Extract(unpack(zip.clone(), b.clone()));
        assert_eq!(extract_job.dirs(), set([&a, &b]));
        assert!(matches!(extract_job.then(), Then::Extracted { archive } if archive == zip));

        let open = Work::Open(unpack(zip.clone(), b.clone()));
        let Then::Open { folder, file } = open.then() else {
            panic!("an open job opens");
        };
        assert_eq!((folder, file), (b.clone(), b.join("in").join("f.txt")));

        let create = Work::Compress(CreateRequest {
            sources: vec![b.join("f.txt")],
            archive: zip.clone(),
            format: ArchiveFormat::Zip,
            level: Level::default(),
        });
        assert_eq!(create.dirs(), set([&a, &b]));
        assert!(matches!(create.then(), Then::Compressed { archive } if archive == zip));
    }

    #[test]
    fn an_archive_notice_tells_how_the_job_went() {
        let zip = Path::new("x.zip");
        let done = compressed(&summary(), "x", zip);
        assert_eq!(done.kind, NoticeKind::Info);
        assert_eq!(
            done.text,
            crate::tr("notice.compressed", &[("name", "x.zip")])
        );

        let skipped = extracted(
            &Summary {
                skipped: 2,
                ..summary()
            },
            "x",
            zip,
        );
        assert!(
            skipped
                .text
                .contains(&crate::tn("notice.transfer.skipped", 2, &[]))
        );

        let cancelled = extracted(
            &Summary {
                cancelled: true,
                ..summary()
            },
            "x",
            zip,
        );
        assert_eq!(
            cancelled.text,
            crate::tn("notice.transfer.cancelled", 1, &[("label", "x")])
        );

        let partial = extracted(&failed(ErrorOp::Copy), "x", zip);
        assert_eq!(partial.kind, NoticeKind::Error);
        assert!(partial.text.contains("boom"), "{}", partial.text);
        assert_eq!(error_sentences(&failed(ErrorOp::Copy)).len(), 3);
    }

    #[test]
    fn an_archive_counts_as_created_unless_cancelled_or_refused() {
        assert!(was_created(&summary()));
        assert!(was_created(&failed(ErrorOp::Copy)));
        assert!(!was_created(&failed(ErrorOp::Preflight)));
        assert!(!was_created(&Summary {
            cancelled: true,
            ..summary()
        }));
    }

    #[test]
    fn a_cleanly_extracted_file_is_opened_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "x").unwrap();
        let finished = opened(&summary(), "f", dir.path(), file.clone());
        assert!(matches!(finished, Finished::Open(path) if path == file));
        assert!(std::fs::metadata(&file).unwrap().permissions().readonly());
        temp::set_read_only(&file, false).unwrap();
        // A file that is not there cannot be protected, which only logs.
        let missing = dir.path().join("gone");
        let finished = opened(&summary(), "f", dir.path(), missing);
        assert!(matches!(finished, Finished::Open(_)));
    }

    #[test]
    fn a_file_that_cannot_be_opened_removes_its_folder_and_says_why() {
        let cancelled = Summary {
            cancelled: true,
            ..summary()
        };
        let cases = [
            (failed(ErrorOp::Copy), NoticeKind::Error),
            (cancelled, NoticeKind::Info),
        ];
        for (s, kind) in cases {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("private");
            std::fs::create_dir(&folder).unwrap();
            let Finished::Apply(outcome) = opened(&s, "f", &folder, folder.join("f.txt")) else {
                panic!("must not open");
            };
            assert_eq!(outcome.notice.kind, kind);
            assert!(!folder.exists());
        }
    }
}
