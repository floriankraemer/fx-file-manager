//! Runs an external search tool and streams its NUL-separated output records.

use crate::engine::{SearchError, SearchProgress};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::Duration;

const CANCEL_POLL: Duration = Duration::from_millis(10);
const QUEUED_RECORDS: usize = 256;

enum Pump {
    Drained,
    Stopped,
}

/// Feeds each record to `on_record` until the tool ends, `on_record` returns false or the search is
/// cancelled; the child is killed in the last two cases. A tool exiting with a code outside
/// `ok_codes` is a failure.
pub(crate) fn stream_records(
    mut cmd: Command,
    progress: &SearchProgress,
    ok_codes: &[i32],
    mut on_record: impl FnMut(&[u8]) -> bool,
) -> Result<(), SearchError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd.spawn().map_err(|e| spawn_error(&program, &e))?;
    let stdout = child.stdout.take().ok_or_else(|| failed(&program))?;
    let (tx, rx) = mpsc::sync_channel(QUEUED_RECORDS);
    let reader = thread::spawn(move || read_records(stdout, &tx));
    let pump = pump(&rx, progress, &mut on_record);
    drop(rx);
    let status = finish(&mut child, matches!(pump, Pump::Stopped));
    let _ = reader.join();
    match (pump, status) {
        (Pump::Drained, Some(status)) if !accepted(status, ok_codes) => Err(SearchError::Failed(
            format!("{program} exited with {status}"),
        )),
        _ => Ok(()),
    }
}

fn pump(
    rx: &Receiver<Vec<u8>>,
    progress: &SearchProgress,
    on_record: &mut impl FnMut(&[u8]) -> bool,
) -> Pump {
    loop {
        if progress.is_cancelled() {
            return Pump::Stopped;
        }
        match rx.recv_timeout(CANCEL_POLL) {
            Ok(record) if !on_record(&record) => return Pump::Stopped,
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Pump::Drained,
        }
    }
}

fn finish(child: &mut Child, kill: bool) -> Option<ExitStatus> {
    if kill {
        let _ = child.kill();
    }
    child.wait().ok()
}

fn accepted(status: ExitStatus, ok_codes: &[i32]) -> bool {
    status.code().is_some_and(|code| ok_codes.contains(&code))
}

fn read_records(stdout: ChildStdout, tx: &SyncSender<Vec<u8>>) {
    let mut reader = BufReader::with_capacity(64 * 1024, stdout);
    let mut record = Vec::new();
    loop {
        match reader.read_until(0, &mut record) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if record.last() == Some(&0) {
            record.pop();
        }
        if tx.send(std::mem::take(&mut record)).is_err() {
            return;
        }
    }
}

fn spawn_error(program: &str, err: &std::io::Error) -> SearchError {
    match err.kind() {
        std::io::ErrorKind::NotFound => SearchError::Unavailable(format!("{program} not found")),
        _ => SearchError::Failed(format!("{program}: {err}")),
    }
}

fn failed(program: &str) -> SearchError {
    SearchError::Failed(format!("{program}: no output pipe"))
}

/// A record as a path: raw bytes on unix, UTF-8 elsewhere.
pub(crate) fn path_of(record: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(record))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(record).into_owned())
    }
}
