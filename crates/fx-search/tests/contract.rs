//! The contract every engine keeps, checked against a naive std::fs oracle.
//! The walk runs always; engines that index the real system are `#[ignore]`d and only have to
//! return a subset of the oracle, because their index may lag the temp tree.

use fx_core::EntryKind;
use fx_search::{
    BATCH_SIZE, GlobScope, SearchEngine, SearchEvent, SearchOptions, SearchProgress, SearchQuery,
    SearchRequest, WalkEngine,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

type Found = BTreeMap<PathBuf, EntryKind>;

fn build_tree(root: &Path) {
    for name in [
        "a/b/Report.TXT",
        "a/report-final.md",
        ".hidden/report-secret.txt",
        "top.rs",
        "日本語/メモ.txt",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    add_unix_extras(root);
}

#[cfg(unix)]
fn add_unix_extras(root: &Path) {
    use std::os::unix::ffi::OsStrExt;
    let outside = tempfile::tempdir().unwrap().keep();
    fs::write(outside.join("report-outside.txt"), b"x").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link-report")).unwrap();
    let odd = std::ffi::OsStr::from_bytes(b"report-caf\xe9.txt");
    let _ = fs::write(root.join(odd), b"x");
}

#[cfg(not(unix))]
fn add_unix_extras(_root: &Path) {}

fn kind_of(ft: fs::FileType) -> EntryKind {
    if ft.is_symlink() {
        EntryKind::Symlink
    } else if ft.is_dir() {
        EntryKind::Dir
    } else if ft.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

fn oracle(dir: &Path, root: &Path, query: &SearchQuery, out: &mut Found) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = kind_of(entry.file_type().unwrap());
        let path = entry.path();
        let name = entry.file_name();
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if query.matches(name.as_encoded_bytes(), relative.as_bytes()) {
            out.insert(path.clone(), kind);
        }
        if kind == EntryKind::Dir {
            oracle(&path, root, query, out);
        }
    }
}

fn run(engine: &dyn SearchEngine, root: &Path, query: &SearchQuery) -> Vec<fx_search::Hit> {
    let progress = SearchProgress::default();
    let req = SearchRequest {
        root,
        query,
        limit: usize::MAX,
        progress: &progress,
    };
    let hits = Mutex::new(Vec::new());
    let sink = |event| {
        if let SearchEvent::Hits(batch) = event {
            assert!(!batch.is_empty() && batch.len() <= BATCH_SIZE);
            hits.lock().unwrap().extend(batch);
        }
    };
    engine.search(&req, &sink).unwrap();
    hits.into_inner().unwrap()
}

fn queries() -> Vec<SearchQuery> {
    let name = SearchOptions::default();
    let relative = SearchOptions {
        scope: GlobScope::RelativePath,
        ..name
    };
    vec![
        SearchQuery::new("report", name),
        SearchQuery::new("REPORT", name),
        SearchQuery::new("*.rs", name),
        SearchQuery::new("a/*.md", relative),
        SearchQuery::new("メモ", name),
        SearchQuery::new("", name),
    ]
}

/// Walk: hits equal the oracle. Index engines: hits are a subset. Both: nothing outside the root,
/// never the root itself, and the hidden flag matches the dot-folder rule.
fn run_contract(engine: &dyn SearchEngine, exact: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    build_tree(root);
    for query in queries() {
        let mut expected = Found::new();
        oracle(root, root, &query, &mut expected);
        let hits = run(engine, root, &query);
        for hit in &hits {
            assert!(hit.path.starts_with(root) && hit.path != root);
            let dotted = hit
                .path
                .strip_prefix(root)
                .unwrap()
                .components()
                .any(|c| c.as_os_str().as_encoded_bytes().first() == Some(&b'.'));
            assert_eq!(
                hit.hidden,
                dotted && cfg!(unix) || hit.hidden && !cfg!(unix)
            );
        }
        let got: Found = hits.into_iter().map(|h| (h.path, h.kind)).collect();
        if exact {
            assert_eq!(got, expected, "{query:?}");
        } else {
            assert!(
                got.iter().all(|(p, k)| expected.get(p) == Some(k)),
                "{query:?}"
            );
        }
    }
}

#[test]
fn walk_equals_the_oracle() {
    run_contract(&WalkEngine, true);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs plocate and its database"]
fn plocate_keeps_the_contract() {
    run_contract(&fx_search::engines::plocate::PlocateEngine::new(), false);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs Spotlight indexing"]
fn spotlight_keeps_the_contract() {
    run_contract(&fx_search::engines::spotlight::SpotlightEngine, false);
}

#[cfg(windows)]
#[test]
#[ignore = "needs a running Everything"]
fn everything_keeps_the_contract() {
    run_contract(&fx_search::engines::everything::EverythingEngine, false);
}

#[cfg(windows)]
#[test]
#[ignore = "needs the Windows Search service"]
fn windows_search_keeps_the_contract() {
    run_contract(
        &fx_search::engines::windows_search::WindowsSearchEngine,
        false,
    );
}
