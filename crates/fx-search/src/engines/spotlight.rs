//! Spotlight through `mdfind`: answers from the volume's metadata index, verified against the disk.

use super::subprocess::{path_of, stream_records};
use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchRequest,
};
use crate::filter::HitFilter;
use crate::query::SearchQuery;
use crate::types::SearchEvent;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering::Relaxed;

/// The index follows the disk within seconds, so it reports no age and counts as live.
pub struct SpotlightEngine;

impl SearchEngine for SpotlightEngine {
    fn id(&self) -> &'static str {
        "spotlight"
    }

    fn name_key(&self) -> &'static str {
        "search.engine.spotlight"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: false,
            relative_path_glob: false,
        }
    }

    fn availability(&self, root: &Path) -> Availability {
        match Command::new("mdutil").arg("-s").arg(root).output() {
            Ok(out) if indexing_enabled(&String::from_utf8_lossy(&out.stdout)) => {
                Availability::Ready { index_as_of: None }
            }
            Ok(_) => Availability::NotCovered,
            Err(_) => Availability::Unavailable("mdutil is not available".to_string()),
        }
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        let mut cmd = Command::new("mdfind");
        cmd.arg("-0")
            .arg("-onlyin")
            .arg(req.root)
            .arg(name_predicate(req.query));
        let mut filter = HitFilter::new(req.root, req.query, sink);
        stream_records(cmd, req.progress, &[0], |record| {
            req.progress.scanned.fetch_add(1, Relaxed);
            filter.push(&path_of(record));
            filter.accepted() < req.limit
        })?;
        Ok(SearchOutcome {
            scanned: req.progress.scanned(),
            dropped_stale: filter.finish(),
            ..SearchOutcome::default()
        })
    }
}

/// `mdutil -s <path>` prints "Indexing enabled." for an indexed volume.
pub fn indexing_enabled(mdutil_output: &str) -> bool {
    mdutil_output.contains("Indexing enabled")
}

/// A `kMDItemFSName` wildcard predicate that never excludes a real match: `?` widens to `*`,
/// and relative-path globs fetch every name below the root.
pub fn name_predicate(query: &SearchQuery) -> String {
    let text = String::from_utf8_lossy(query.pattern_bytes());
    let body = match (query.matches_relative(), query.is_glob()) {
        (true, _) => "*".to_string(),
        (false, true) => escape(&text).replace('?', "*"),
        (false, false) => format!("*{}*", escape(&text)),
    };
    let fold = if query.options().case_sensitive {
        ""
    } else {
        "c"
    };
    format!("kMDItemFSName == \"{body}\"{fold}")
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{GlobScope, SearchOptions};

    fn predicate(text: &str, options: SearchOptions) -> String {
        name_predicate(&SearchQuery::new(text, options))
    }

    #[test]
    fn predicate_wraps_substrings_and_widens_globs() {
        let fold = SearchOptions::default();
        assert_eq!(predicate("Foo", fold), "kMDItemFSName == \"*foo*\"c");
        assert_eq!(predicate("a?c*.rs", fold), "kMDItemFSName == \"a*c*.rs\"c");
        assert_eq!(predicate("", fold), "kMDItemFSName == \"**\"c");
        let exact = SearchOptions {
            case_sensitive: true,
            ..fold
        };
        assert_eq!(predicate("Fo\"o", exact), "kMDItemFSName == \"*Fo\\\"o*\"");
        let relative = SearchOptions {
            scope: GlobScope::RelativePath,
            ..fold
        };
        assert_eq!(predicate("a/*.md", relative), "kMDItemFSName == \"*\"c");
    }

    #[test]
    fn mdutil_status_is_parsed() {
        assert!(indexing_enabled(
            "/System/Volumes/Data:\n\tIndexing enabled.\n"
        ));
        assert!(!indexing_enabled("/Volumes/X:\n\tIndexing disabled.\n"));
    }
}
