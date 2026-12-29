//! The preview pane's state machine: debounce, one cancellable worker per request, result cache.

use super::cache::{CacheKey, PreviewCache};
use super::{Preview, PreviewContent, PreviewMode, has_rendered_form, load_preview};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a selection must rest before its file is read, so arrowing through a folder stays cheap.
pub const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(50);

struct Done {
    generation: u64,
    preview: Arc<Preview>,
}

pub struct Previewer {
    tx: Sender<Done>,
    rx: Receiver<Done>,
    generation: Arc<AtomicU64>,
    path: Option<PathBuf>,
    content: PreviewContent,
    mode: PreviewMode,
    /// A change of mode is loading; the switch that caused it has to stay.
    switching: bool,
    deadline: Option<Instant>,
    cache: Arc<Mutex<PreviewCache>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Previewer {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            generation: Arc::new(AtomicU64::new(0)),
            path: None,
            content: PreviewContent::Empty,
            mode: PreviewMode::default(),
            switching: false,
            deadline: None,
            cache: Arc::default(),
            wake,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn content(&self) -> &PreviewContent {
        &self.content
    }

    pub fn mode(&self) -> PreviewMode {
        self.mode
    }

    /// Reloads the current file at once. A network file not yet confirmed stays unconfirmed.
    pub fn set_mode(&mut self, mode: PreviewMode) {
        if mode == self.mode {
            return;
        }
        self.mode = mode;
        if matches!(
            self.content,
            PreviewContent::Empty | PreviewContent::NeedsConfirm
        ) {
            return;
        }
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.deadline = None;
        self.switching = true;
        self.content = PreviewContent::Loading;
        self.spawn();
    }

    /// Whether the current file can be switched between its rendered form and its source.
    pub fn has_modes(&self) -> bool {
        let rendered = matches!(
            &self.content,
            PreviewContent::Ready(p) if matches!(**p, Preview::Markdown { .. } | Preview::Page { .. })
        );
        let source =
            self.mode == PreviewMode::Source && self.path.as_deref().is_some_and(has_rendered_form);
        self.switching || rendered || source
    }

    /// When the pending debounce ends; the UI should poll again then.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Points the preview at `path` (or at nothing). Does no I/O; cancels whatever was loading.
    pub fn request(&mut self, path: Option<PathBuf>, networked: bool) {
        if path == self.path {
            return;
        }
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.deadline = None;
        self.switching = false;
        self.content = match (&path, networked) {
            (None, _) => PreviewContent::Empty,
            (Some(_), true) => PreviewContent::NeedsConfirm,
            (Some(_), false) => {
                self.deadline = Some(Instant::now() + PREVIEW_DEBOUNCE);
                PreviewContent::Loading
            }
        };
        self.path = path;
    }

    /// Starts loading a file on network storage that was held back.
    pub fn confirm(&mut self) {
        if !matches!(self.content, PreviewContent::NeedsConfirm) {
            return;
        }
        self.content = PreviewContent::Loading;
        self.spawn();
    }

    /// Starts the load once the debounce is over and takes in finished results. True if the content changed.
    pub fn poll(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|d| now >= d) {
            self.deadline = None;
            self.spawn();
        }
        let mut changed = false;
        while let Ok(done) = self.rx.try_recv() {
            if done.generation != self.generation.load(Ordering::Relaxed) {
                continue;
            }
            self.content = PreviewContent::Ready(done.preview);
            self.switching = false;
            changed = true;
        }
        changed
    }

    fn spawn(&self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let generation = self.generation.load(Ordering::Relaxed);
        let job = Job {
            path,
            mode: self.mode,
            generation,
            current: Arc::clone(&self.generation),
            cache: Arc::clone(&self.cache),
            tx: self.tx.clone(),
            wake: Arc::clone(&self.wake),
        };
        std::thread::spawn(move || job.run());
    }
}

struct Job {
    path: PathBuf,
    mode: PreviewMode,
    generation: u64,
    current: Arc<AtomicU64>,
    cache: Arc<Mutex<PreviewCache>>,
    tx: Sender<Done>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Job {
    fn run(self) {
        let Some(preview) = self.build() else {
            return;
        };
        let done = Done {
            generation: self.generation,
            preview,
        };
        if self.tx.send(done).is_ok() {
            (self.wake)();
        }
    }

    /// Serves the cache when the file is unchanged, loads otherwise. `None` when cancelled.
    fn build(&self) -> Option<Arc<Preview>> {
        let key = cache_key(&self.path, self.mode);
        if let Some(hit) = key.as_ref().and_then(|k| self.lock().get(k)) {
            return Some(hit);
        }
        let preview = load_preview(&self.path, self.mode, &self.current, self.generation)?;
        let preview = Arc::new(preview);
        if let Some(key) = key.filter(|_| is_lasting(&self.path, self.mode, &preview)) {
            self.lock().insert(key, Arc::clone(&preview));
        }
        Some(preview)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PreviewCache> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Failures are often transient (permissions, a file still being written, a browser timing out), so
/// neither they nor the source shown in place of a failed rendering are cached.
fn is_lasting(path: &Path, mode: PreviewMode, preview: &Preview) -> bool {
    let fallback = mode == PreviewMode::Rendered
        && matches!(preview, Preview::Text { .. })
        && has_rendered_form(path);
    !fallback && !matches!(preview, Preview::Failed(_))
}

fn cache_key(path: &Path, mode: PreviewMode) -> Option<CacheKey> {
    let meta = std::fs::metadata(path).ok()?;
    Some(CacheKey {
        path: path.to_path_buf(),
        mode,
        modified: meta.modified().ok(),
        size: meta.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    fn previewer() -> (Previewer, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&wakes);
        let wake = Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        (Previewer::new(wake), wakes)
    }

    /// Polls past the debounce until a result lands.
    fn wait_ready(p: &mut Previewer) -> Arc<Preview> {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            p.poll(Instant::now() + PREVIEW_DEBOUNCE);
            if let PreviewContent::Ready(preview) = p.content() {
                return Arc::clone(preview);
            }
            assert!(Instant::now() < end, "preview did not finish");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn file(dir: &tempfile::TempDir, name: &str, body: &str) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, body).unwrap();
        path
    }

    fn text_of(preview: &Preview) -> &str {
        match preview {
            Preview::Text { text, .. } => text,
            other => panic!("not text: {other:?}"),
        }
    }

    #[test]
    fn request_returns_loading_without_touching_the_file_system() {
        let (mut p, wakes) = previewer();
        p.request(Some(PathBuf::from("/does/not/exist")), false);
        assert!(matches!(p.content(), PreviewContent::Loading));
        assert!(p.next_deadline().is_some());
        thread::sleep(Duration::from_millis(20));
        assert_eq!(wakes.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn poll_before_the_deadline_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, wakes) = previewer();
        p.request(Some(file(&dir, "a.txt", "a")), false);
        let early = p.next_deadline().unwrap() - Duration::from_millis(1);
        assert!(!p.poll(early));
        thread::sleep(Duration::from_millis(100));
        assert!(!p.poll(early));
        assert!(matches!(p.content(), PreviewContent::Loading));
        assert_eq!(wakes.load(Ordering::Relaxed), 0);
        assert!(p.next_deadline().is_some());
    }

    #[test]
    fn poll_at_the_deadline_loads_and_wakes() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, wakes) = previewer();
        p.request(Some(file(&dir, "a.txt", "alpha")), false);
        let ready = wait_ready(&mut p);
        assert_eq!(text_of(&ready), "alpha");
        assert!(p.next_deadline().is_none());
        assert!(wakes.load(Ordering::Relaxed) >= 1);
    }

    #[test]
    fn requesting_nothing_empties_the_pane() {
        let (mut p, _) = previewer();
        p.request(Some(PathBuf::from("x")), false);
        p.request(None, false);
        assert!(matches!(p.content(), PreviewContent::Empty));
        assert!(p.next_deadline().is_none());
        assert!(p.path().is_none());
    }

    #[test]
    fn same_path_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        let a = file(&dir, "a.txt", "a");
        p.request(Some(a.clone()), false);
        let deadline = p.next_deadline();
        p.request(Some(a), false);
        assert_eq!(p.next_deadline(), deadline);
    }

    #[test]
    fn a_superseded_result_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        p.request(Some(file(&dir, "a.txt", "alpha")), false);
        p.poll(Instant::now() + PREVIEW_DEBOUNCE);
        p.request(Some(file(&dir, "b.txt", "beta")), false);
        assert!(matches!(p.content(), PreviewContent::Loading));
        let ready = wait_ready(&mut p);
        assert_eq!(text_of(&ready), "beta");
        thread::sleep(Duration::from_millis(50));
        p.poll(Instant::now());
        let PreviewContent::Ready(still) = p.content() else {
            panic!("content was replaced");
        };
        assert_eq!(text_of(still), "beta");
    }

    #[test]
    fn networked_files_wait_for_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, wakes) = previewer();
        p.request(Some(file(&dir, "a.txt", "remote")), true);
        assert!(matches!(p.content(), PreviewContent::NeedsConfirm));
        assert!(p.next_deadline().is_none());
        p.poll(Instant::now() + Duration::from_secs(1));
        thread::sleep(Duration::from_millis(30));
        assert_eq!(wakes.load(Ordering::Relaxed), 0);
        p.confirm();
        assert!(matches!(p.content(), PreviewContent::Loading));
        assert_eq!(text_of(&wait_ready(&mut p)), "remote");
    }

    #[test]
    fn confirm_without_a_pending_confirmation_does_nothing() {
        let (mut p, _) = previewer();
        p.confirm();
        assert!(matches!(p.content(), PreviewContent::Empty));
    }

    fn reload(p: &mut Previewer, path: &Path) -> Arc<Preview> {
        p.request(None, false);
        p.request(Some(path.to_path_buf()), false);
        wait_ready(p)
    }

    #[test]
    fn unchanged_file_is_served_from_the_cache_and_a_modified_one_is_reloaded() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        let path = file(&dir, "a.txt", "one");
        p.request(Some(path.clone()), false);
        let first = wait_ready(&mut p);
        assert!(Arc::ptr_eq(&first, &reload(&mut p, &path)));
        std::fs::write(&path, "two!").unwrap();
        let second = reload(&mut p, &path);
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(text_of(&second), "two!");
    }

    fn switch(p: &mut Previewer, mode: PreviewMode) -> Arc<Preview> {
        p.set_mode(mode);
        wait_ready(p)
    }

    #[test]
    fn a_change_of_mode_reloads_at_once_and_both_forms_are_cached() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        p.request(Some(file(&dir, "a.md", "# title")), false);
        let rendered = wait_ready(&mut p);
        assert!(matches!(*rendered, Preview::Markdown { .. }));
        p.set_mode(PreviewMode::Source);
        assert!(matches!(p.content(), PreviewContent::Loading));
        assert!(p.next_deadline().is_none(), "no debounce");
        let source = wait_ready(&mut p);
        assert_eq!(text_of(&source), "# title");
        assert!(Arc::ptr_eq(
            &rendered,
            &switch(&mut p, PreviewMode::Rendered)
        ));
        assert!(Arc::ptr_eq(&source, &switch(&mut p, PreviewMode::Source)));
    }

    #[test]
    fn a_change_of_mode_does_not_confirm_a_network_file() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, wakes) = previewer();
        p.request(Some(file(&dir, "a.md", "# title")), true);
        p.set_mode(PreviewMode::Source);
        assert!(matches!(p.content(), PreviewContent::NeedsConfirm));
        assert_eq!(wakes.load(Ordering::Relaxed), 0);
        p.confirm();
        assert_eq!(text_of(&wait_ready(&mut p)), "# title");
        p.set_mode(PreviewMode::Rendered);
        assert!(
            matches!(p.content(), PreviewContent::Loading),
            "not asked again"
        );
        assert!(matches!(*wait_ready(&mut p), Preview::Markdown { .. }));
    }

    #[test]
    fn the_switch_is_offered_only_for_files_with_two_forms() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        assert!(!p.has_modes(), "empty");
        p.request(Some(file(&dir, "a.md", "# title")), true);
        assert!(!p.has_modes(), "unconfirmed");
        p.request(Some(file(&dir, "b.md", "# title")), false);
        assert!(!p.has_modes(), "first load");
        wait_ready(&mut p);
        assert!(p.has_modes(), "rendered");
        p.set_mode(PreviewMode::Source);
        assert!(p.has_modes(), "switching");
        wait_ready(&mut p);
        assert!(p.has_modes(), "source");
        p.request(Some(file(&dir, "a.txt", "plain")), false);
        wait_ready(&mut p);
        assert!(!p.has_modes(), "plain text");
        p.request(None, false);
        assert!(!p.has_modes(), "emptied");
    }

    #[test]
    fn source_shown_for_a_failed_rendering_is_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        // Too large to render, whether or not a browser is installed.
        let path = file(&dir, "a.html", &"x".repeat(4 * 1024 * 1024 + 1));
        p.request(Some(path.clone()), false);
        let first = wait_ready(&mut p);
        assert!(matches!(*first, Preview::Text { .. }));
        assert!(!Arc::ptr_eq(&first, &reload(&mut p, &path)));
        let source = switch(&mut p, PreviewMode::Source);
        assert!(Arc::ptr_eq(&source, &reload(&mut p, &path)));
    }

    #[test]
    fn failures_are_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = previewer();
        let path = dir.path().join("late.txt");
        p.request(Some(path.clone()), false);
        assert!(matches!(*wait_ready(&mut p), Preview::Failed(_)));
        std::fs::write(&path, "now here").unwrap();
        assert_eq!(text_of(&reload(&mut p, &path)), "now here");
    }
}
