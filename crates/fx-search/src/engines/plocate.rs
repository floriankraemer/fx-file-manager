//! plocate: answers from the system-wide locate database, filtered and verified against the disk.

use super::subprocess::{path_of, stream_records};
use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchRequest,
};
use crate::filter::HitFilter;
use crate::query::SearchQuery;
use crate::types::SearchEvent;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

const DEFAULT_DB: &str = "/var/lib/plocate/plocate.db";
const PSEUDO_FILE_SYSTEMS: [&str; 4] = ["/proc", "/sys", "/dev", "/run"];

#[derive(Default)]
pub struct PlocateEngine {
    program: Option<PathBuf>,
    db: Option<PathBuf>,
}

impl PlocateEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses this binary and database instead of `PATH` and the system database.
    pub fn with_program_and_db(program: PathBuf, db: PathBuf) -> Self {
        Self {
            program: Some(program),
            db: Some(db),
        }
    }

    fn program(&self) -> Option<PathBuf> {
        if let Some(program) = &self.program {
            return Some(program.clone());
        }
        find_in_path("plocate", &std::env::var_os("PATH")?)
    }

    fn db_path(&self) -> PathBuf {
        if let Some(db) = &self.db {
            return db.clone();
        }
        let from_env = std::env::var_os("PLOCATE_DB");
        let first = from_env
            .as_deref()
            .and_then(|v| std::env::split_paths(v).next());
        first.unwrap_or_else(|| PathBuf::from(DEFAULT_DB))
    }

    fn db_modified(&self) -> Option<SystemTime> {
        std::fs::metadata(self.db_path()).ok()?.modified().ok()
    }
}

impl SearchEngine for PlocateEngine {
    fn id(&self) -> &'static str {
        "plocate"
    }

    fn name_key(&self) -> &'static str {
        "search.engine.plocate"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: false,
            relative_path_glob: true,
        }
    }

    fn availability(&self, root: &Path) -> Availability {
        if self.program().is_none() {
            return Availability::Unavailable("plocate is not installed".to_string());
        }
        if PSEUDO_FILE_SYSTEMS.iter().any(|p| root.starts_with(p)) {
            return Availability::NotCovered;
        }
        match self.db_modified() {
            Some(modified) => Availability::Ready {
                index_as_of: Some(modified),
            },
            None => Availability::Unavailable("the plocate database is missing".to_string()),
        }
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        let program = self
            .program()
            .ok_or_else(|| SearchError::Unavailable("plocate is not installed".to_string()))?;
        let mut cmd = Command::new(program);
        cmd.args(arguments(req.root, req.query, self.db.as_deref()));
        let mut filter = HitFilter::new(req.root, req.query, sink);
        stream_records(cmd, req.progress, &[0, 1], |record| {
            req.progress
                .scanned
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            filter.push(&path_of(record));
            filter.accepted() < req.limit
        })?;
        Ok(SearchOutcome {
            scanned: req.progress.scanned(),
            index_as_of: self.db_modified(),
            dropped_stale: filter.finish(),
            ..SearchOutcome::default()
        })
    }
}

/// NUL-separated output, one anchored glob below the root as pre-filter; `matches` decides.
fn arguments(root: &Path, query: &SearchQuery, db: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-0".into()];
    if !query.options().case_sensitive {
        args.push("-i".into());
    }
    if let Some(db) = db {
        args.extend(["-d".into(), db.as_os_str().to_os_string()]);
    }
    args.extend(["--".into(), OsString::from_vec(glob_below(root, query))]);
    args
}

/// plocate reads a pattern with wildcards as a glob over the whole path. `?` becomes `*`: it only
/// widens the pre-filter, and a byte-wise `?` would miss multi-byte characters.
fn glob_below(root: &Path, query: &SearchQuery) -> Vec<u8> {
    let mut glob = escape_literal(trim_trailing_slashes(root.as_os_str().as_bytes()));
    glob.push(b'/');
    let text = query.pattern_bytes();
    if query.matches_relative() {
        glob.extend(glob_text(text));
        return glob;
    }
    glob.push(b'*');
    glob.extend(if query.is_glob() {
        glob_text(text)
    } else {
        escape_literal(text)
    });
    if !query.is_glob() {
        glob.push(b'*');
    }
    glob
}

/// Searches `PATH` for an executable file named `name`.
fn find_in_path(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn trim_trailing_slashes(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|&b| b != b'/').map_or(0, |i| i + 1);
    &bytes[..end]
}

fn escape_literal(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if matches!(b, b'*' | b'?' | b'[' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out
}

fn glob_text(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'?' => out.push(b'*'),
            b'[' | b'\\' => out.extend([b'\\', b]),
            _ => out.push(b),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::SearchProgress;
    use crate::query::{GlobScope, SearchOptions};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    fn glob(root: &str, text: &str, scope: GlobScope) -> String {
        let options = SearchOptions {
            scope,
            ..SearchOptions::default()
        };
        let bytes = glob_below(Path::new(root), &SearchQuery::new(text, options));
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn pre_filter_globs_cover_substrings_name_globs_and_relative_globs() {
        assert_eq!(glob("/r", "Foo", GlobScope::Name), "/r/*foo*");
        assert_eq!(glob("/", "a[b", GlobScope::Name), "/*a\\[b*");
        assert_eq!(glob("/r/s/", "*.rs", GlobScope::Name), "/r/s/**.rs");
        assert_eq!(glob("/r", "a?c", GlobScope::Name), "/r/*a*c");
        assert_eq!(glob("/r", "a/*.md", GlobScope::RelativePath), "/r/a/*.md");
        assert_eq!(glob("/r*", "", GlobScope::Name), "/r\\*/**");
    }

    #[test]
    fn availability_reports_missing_binary_pseudo_roots_and_database_age() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("db");
        let engine = PlocateEngine::with_program_and_db(dir.path().join("plocate"), db.clone());
        assert!(matches!(
            engine.availability(Path::new("/home")),
            Availability::Unavailable(_)
        ));
        std::fs::write(&db, b"x").unwrap();
        assert!(matches!(
            engine.availability(Path::new("/home")),
            Availability::Ready {
                index_as_of: Some(_)
            }
        ));
        assert_eq!(
            engine.availability(Path::new("/proc/1")),
            Availability::NotCovered
        );
    }

    #[test]
    fn streams_the_tool_output_through_the_contract_filter() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("hit.txt"), b"x").unwrap();
        std::fs::write(root.join("other.rs"), b"x").unwrap();
        let script = dir.path().join("fake-plocate");
        let out = format!(
            "{r}/hit.txt\\0{r}/other.rs\\0{r}/ghost-hit.txt\\0{r}\\0/elsewhere/hit.txt\\0",
            r = root.display()
        );
        std::fs::write(&script, format!("#!/bin/sh\nprintf '{out}'\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let engine = PlocateEngine::with_program_and_db(script, dir.path().join("db"));
        let query = SearchQuery::new("hit", SearchOptions::default());
        let progress = SearchProgress::default();
        let req = SearchRequest {
            root: &root,
            query: &query,
            limit: 100,
            progress: &progress,
        };
        let hits = Mutex::new(Vec::new());
        let sink = |e| {
            if let SearchEvent::Hits(h) = e {
                hits.lock().unwrap().extend(h);
            }
        };
        let outcome = engine.search(&req, &sink).unwrap();
        let hits = hits.into_inner().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, root.join("hit.txt"));
        assert_eq!(outcome.dropped_stale, 1);
        assert_eq!(outcome.scanned, 5);
    }

    #[test]
    fn cancelling_kills_a_tool_that_never_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("slow-plocate");
        std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let engine = PlocateEngine::with_program_and_db(script, dir.path().join("db"));
        let query = SearchQuery::new("x", SearchOptions::default());
        let progress = SearchProgress::default();
        progress.cancel();
        let req = SearchRequest {
            root: dir.path(),
            query: &query,
            limit: 10,
            progress: &progress,
        };
        let started = std::time::Instant::now();
        engine.search(&req, &|_| {}).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
    }
}
