//! `fx find`: streams matches to stdout as the chosen engine finds them, unreadable folders to stderr.

use crate::engines::age_text;
use crate::{BackendArg, StorageArg, fmt_duration, fmt_env, os_bytes, plural};
use fx_core::WalkOptions;
use fx_search::{
    EngineRegistry, FallbackReason, GlobScope, Hit, SearchConfig, SearchEvent, SearchOptions,
    SearchProgress, SearchQuery, SearchRequest, Selection, UnreadableFolder, search,
};
use std::io::{self, BufWriter, Stdout, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

#[derive(clap::Args)]
pub(crate) struct FindArgs {
    /// Directory to search.
    path: PathBuf,
    /// Substring, or a glob when it contains `*` or `?`.
    pattern: String,
    /// Match globs against the path relative to the search root instead of the name.
    #[arg(long)]
    relative: bool,
    /// Match letter case exactly; by default ASCII case is ignored.
    #[arg(long)]
    case_sensitive: bool,
    #[arg(long, value_enum, default_value = "native")]
    backend: BackendArg,
    /// Override storage detection.
    #[arg(long, value_enum)]
    storage: Option<StorageArg>,
    /// `auto` uses a fresh index when one covers the folder; otherwise an engine id from `fx engines`.
    #[arg(long, default_value = "auto")]
    engine: String,
    /// Suppress match output and unreadable-folder lines, only the summary.
    #[arg(long)]
    quiet: bool,
}

impl FindArgs {
    fn search_options(&self) -> SearchOptions {
        SearchOptions {
            scope: if self.relative {
                GlobScope::RelativePath
            } else {
                GlobScope::Name
            },
            case_sensitive: self.case_sensitive,
        }
    }

    fn walk_options(&self) -> WalkOptions {
        WalkOptions {
            backend: self.backend.into(),
            storage: self.storage.map(Into::into),
        }
    }
}

pub(crate) fn run(args: &FindArgs) -> Result<(), Box<dyn std::error::Error>> {
    crate::remote::reject("find", &[args.path.as_path()])?;
    let query = SearchQuery::new(&args.pattern, args.search_options());
    let registry = EngineRegistry::default_engines();
    let config = SearchConfig {
        engine: args.engine.clone(),
        ..SearchConfig::default()
    };
    let selection = registry.pick(&args.path, &config);
    let progress = SearchProgress::default();
    let sink = Sink::new(args.quiet, Instant::now());

    let start = Instant::now();
    let environment = run_engine(args, &selection, &query, &progress, &sink)?;
    let elapsed = start.elapsed();

    sink.finish()?;
    print_summary(&sink, &progress, &selection, &environment, elapsed);
    Ok(())
}

/// The live walk keeps the `--backend` and `--storage` overrides and reports the storage it found;
/// an index engine has neither. Returns the environment note for the summary.
fn run_engine(
    args: &FindArgs,
    selection: &Selection<'_>,
    query: &SearchQuery,
    progress: &SearchProgress,
    sink: &Sink,
) -> Result<String, Box<dyn std::error::Error>> {
    if selection.engine.capabilities().live {
        let walked = search(
            &args.path,
            query,
            &args.walk_options(),
            &progress.control,
            |event| sink.on_event(event),
        )?;
        return Ok(fmt_env(walked.storage, &walked.strategy));
    }
    let request = SearchRequest {
        root: &args.path,
        query,
        limit: usize::MAX,
        progress,
    };
    let outcome = selection
        .engine
        .search(&request, &|event| sink.on_event(event))?;
    let stale = plural(
        outcome.dropped_stale,
        "outdated result removed",
        "outdated results removed",
    );
    Ok(format!("index, {stale}"))
}

/// Receives events from many threads; keeps output lines whole and the first write error.
struct Sink {
    quiet: bool,
    started: Instant,
    matches: AtomicU64,
    first_result: OnceLock<Duration>,
    stdout: Mutex<HitStream>,
}

struct HitStream {
    out: BufWriter<Stdout>,
    error: Option<io::Error>,
}

impl Sink {
    fn new(quiet: bool, started: Instant) -> Self {
        Self {
            quiet,
            started,
            matches: AtomicU64::new(0),
            first_result: OnceLock::new(),
            stdout: Mutex::new(HitStream {
                out: BufWriter::with_capacity(64 * 1024, io::stdout()),
                error: None,
            }),
        }
    }

    fn on_event(&self, event: SearchEvent) {
        match event {
            SearchEvent::Hits(hits) => self.on_hits(&hits),
            SearchEvent::Unreadable(folder) => self.on_unreadable(&folder),
        }
    }

    fn on_hits(&self, hits: &[Hit]) {
        self.first_result.get_or_init(|| self.started.elapsed());
        self.matches.fetch_add(hits.len() as u64, Ordering::Relaxed);
        if !self.quiet {
            self.write_hits(hits);
        }
    }

    fn write_hits(&self, hits: &[Hit]) {
        let block = hit_block(hits);
        let mut stream = self.stdout.lock().unwrap();
        if stream.error.is_some() {
            return;
        }
        if let Err(e) = stream.out.write_all(&block) {
            stream.error = Some(e);
        }
    }

    fn on_unreadable(&self, folder: &UnreadableFolder) {
        if !self.quiet {
            eprintln!("unreadable: {}: {}", folder.path.display(), folder.error);
        }
    }

    fn finish(&self) -> io::Result<()> {
        let mut stream = self.stdout.lock().unwrap();
        if let Some(e) = stream.error.take() {
            return Err(e);
        }
        stream.out.flush()
    }

    fn matches(&self) -> u64 {
        self.matches.load(Ordering::Relaxed)
    }

    fn first_result(&self) -> Option<Duration> {
        self.first_result.get().copied()
    }
}

/// One path per line, raw bytes on Unix; sized up front so a block is one allocation.
fn hit_block(hits: &[Hit]) -> Vec<u8> {
    let len: usize = hits
        .iter()
        .map(|h| h.path.as_os_str().as_encoded_bytes().len() + 1)
        .sum();
    let mut block = Vec::with_capacity(len);
    for hit in hits {
        block.extend_from_slice(&os_bytes(hit.path.as_os_str()));
        block.push(b'\n');
    }
    block
}

fn print_summary(
    sink: &Sink,
    progress: &SearchProgress,
    selection: &Selection<'_>,
    environment: &str,
    elapsed: Duration,
) {
    eprintln!(
        "{} · {} scanned{} · {} · total {} · {} · {}",
        plural(sink.matches(), "match", "matches"),
        plural(progress.scanned(), "dir", "dirs"),
        unreadable_note(progress.unreadable()),
        first_result_note(sink.first_result()),
        fmt_duration(elapsed),
        environment,
        engine_note(selection, SystemTime::now()),
    );
}

/// `engine everything (updated 2 minutes ago)`, plus why the walk answered when the chosen engine could not.
fn engine_note(selection: &Selection<'_>, now: SystemTime) -> String {
    let mut note = format!("engine {}", selection.engine.id());
    if let Some(as_of) = selection.index_as_of {
        note.push_str(&format!(" ({})", age_text(as_of, now)));
    }
    if let Some(reason) = &selection.fallback {
        note.push_str(&format!(", {}", fallback_text(reason)));
    }
    note
}

fn fallback_text(reason: &FallbackReason) -> String {
    match reason {
        FallbackReason::UnknownEngine(id) => format!("no engine named {id}, searched live"),
        FallbackReason::NotCovered { engine } => {
            format!("{engine} does not index this folder, searched live")
        }
        FallbackReason::Unavailable { engine, reason } => {
            format!("{engine} is unavailable ({reason}), searched live")
        }
    }
}

fn unreadable_note(count: u64) -> String {
    if count == 0 {
        String::new()
    } else {
        format!(", {count} unreadable")
    }
}

fn first_result_note(first: Option<Duration>) -> String {
    first.map_or("no match".to_owned(), |d| {
        format!("first result {}", fmt_duration(d))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::EntryKind;

    #[test]
    fn hit_block_is_one_path_per_line() {
        let hits = [
            Hit {
                path: PathBuf::from("/r/a.txt"),
                kind: EntryKind::File,
                hidden: false,
            },
            Hit {
                path: PathBuf::from("/r/b"),
                kind: EntryKind::Dir,
                hidden: true,
            },
        ];
        assert_eq!(hit_block(&hits), b"/r/a.txt\n/r/b\n");
    }

    #[test]
    fn summary_notes() {
        assert_eq!(unreadable_note(0), "");
        assert_eq!(unreadable_note(2), ", 2 unreadable");
        assert_eq!(first_result_note(None), "no match");
    }
}
