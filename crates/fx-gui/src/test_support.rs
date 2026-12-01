//! Fixtures shared by the unit tests of several modules.

use fx_app::Explorer;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// An explorer whose active tab shows the finished search results for one file.
pub fn searching_explorer() -> Explorer {
    let dir = std::env::temp_dir().join(format!("fx-search-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.txt"), b"").unwrap();
    let mut explorer = Explorer::new(dir, || {});
    explorer.request_search("alpha");
    wait_for(&mut explorer, |e| {
        e.search().is_some_and(|s| !s.is_running())
    });
    explorer
}

/// An explorer showing a fresh folder with `alpha.txt` and `alpha.zip`; the folder is returned too.
pub fn archive_explorer(tag: &str) -> (Explorer, PathBuf) {
    let dir = std::env::temp_dir().join(format!("fx-archive-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.txt"), b"alpha").unwrap();
    let mut explorer = Explorer::new(dir.clone(), || {});
    wait_for(&mut explorer, |e| e.entry_path(0).is_some());
    explorer.compress_to_zip(&[0]);
    wait_for(&mut explorer, |e| {
        !e.transfers_active() && e.archive_name_taken("alpha.zip")
    });
    (explorer, dir)
}

/// Polls until `done`.
pub fn wait_for(explorer: &mut Explorer, done: impl Fn(&Explorer) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(explorer) {
        assert!(Instant::now() < deadline, "the explorer did not get there");
        explorer.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}
