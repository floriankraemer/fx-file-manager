use super::{Meta, MetaCache, MetaLoader, MetaNeeds};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant};

const DATES: MetaNeeds = MetaNeeds {
    dates: true,
    exif: false,
    id3: false,
};

fn padded(text: &str, len: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(len, 0);
    bytes
}

fn mp3_with_id3v1() -> Vec<u8> {
    let mut mp3 = [0xFF, 0xFB, 0x90, 0x00].repeat(64);
    mp3.extend(b"TAG");
    mp3.extend(padded("Title", 30));
    mp3.extend(padded("Artist", 30));
    mp3.extend(padded("Album", 30));
    mp3.extend(b"1999");
    mp3.extend(padded("", 28));
    mp3.extend([0, 4, 0]);
    mp3
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what} did not finish in time");
        thread::sleep(Duration::from_millis(1));
    }
}

fn load(paths: Vec<PathBuf>, needs: MetaNeeds) -> (MetaCache, (usize, usize)) {
    let mut loader = MetaLoader::start(paths, needs, Arc::new(|| {}));
    let mut cache = MetaCache::new();
    wait_until("the metadata load", || {
        loader.poll(&mut cache);
        loader.finished()
    });
    (cache, loader.progress())
}

fn files(dir: &std::path::Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| {
            let path = dir.join(name);
            fs::write(&path, b"x").unwrap();
            path
        })
        .collect()
}

#[test]
fn file_dates_are_read_for_every_path() {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &["a.txt", "b.txt", "c.txt"]);
    let (cache, progress) = load(paths.clone(), DATES);
    assert_eq!(progress, (3, 3));
    for path in &paths {
        let modified = cache[path].modified.expect("modified date");
        assert!(modified.year >= 2020, "{modified:?}");
        assert!(modified.month >= 1 && modified.day >= 1);
        assert_eq!(cache[path].exif_date, None);
    }
}

#[test]
fn only_the_requested_groups_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let mp3 = dir.path().join("a.mp3");
    fs::write(&mp3, mp3_with_id3v1()).unwrap();
    let text = files(dir.path(), &["b.txt"]).remove(0);
    let needs = MetaNeeds {
        id3: true,
        ..MetaNeeds::default()
    };
    let (cache, _) = load(vec![mp3.clone(), text.clone()], needs);
    assert_eq!(cache[&mp3].artist.as_deref(), Some("Artist"));
    assert_eq!(cache[&mp3].track, Some(4));
    assert_eq!(cache[&mp3].modified, None);
    assert_eq!(cache[&text], Meta::default());
}

#[test]
fn unreadable_exif_leaves_the_value_empty() {
    let dir = tempfile::tempdir().unwrap();
    let jpg = dir.path().join("a.jpg");
    fs::write(&jpg, b"not a jpeg").unwrap();
    let needs = MetaNeeds {
        exif: true,
        ..MetaNeeds::default()
    };
    let (cache, _) = load(vec![jpg.clone()], needs);
    assert_eq!(cache[&jpg], Meta::default());
}

#[test]
fn a_chain_without_metadata_needs_no_loading() {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &["a.txt"]);
    let mut loader = MetaLoader::start(paths, MetaNeeds::default(), Arc::new(|| {}));
    assert!(loader.finished());
    let mut cache = MetaCache::new();
    assert!(!loader.poll(&mut cache));
    assert!(cache.is_empty());
}

#[test]
fn a_missing_file_still_counts_as_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let ghost = dir.path().join("ghost.txt");
    let (cache, progress) = load(vec![ghost.clone()], DATES);
    assert_eq!(progress, (1, 1));
    assert_eq!(cache[&ghost], Meta::default());
}

#[test]
fn many_paths_arrive_in_several_batches() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..200).map(|i| format!("f{i}.txt")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let paths = files(dir.path(), &refs);
    let (cache, progress) = load(paths, DATES);
    assert_eq!(progress, (200, 200));
    assert_eq!(cache.len(), 200);
}

#[test]
fn poll_reports_whether_it_added_anything() {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &["a.txt"]);
    let mut loader = MetaLoader::start(paths, DATES, Arc::new(|| {}));
    let mut cache = MetaCache::new();
    let mut added = false;
    wait_until("the metadata load", || {
        added |= loader.poll(&mut cache);
        loader.finished()
    });
    assert!(added);
    assert!(!loader.poll(&mut cache));
}

#[test]
fn the_ui_is_woken_when_the_load_ends() {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &["a.txt"]);
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    let _loader = MetaLoader::start(
        paths,
        DATES,
        Arc::new(move || {
            counter.fetch_add(1, Relaxed);
        }),
    );
    wait_until("the wake", || wakes.load(Relaxed) > 0);
}
