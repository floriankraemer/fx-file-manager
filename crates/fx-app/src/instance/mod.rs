//! Optional single-instance mode: the first fx process owns the windows, later launches ask it to
//! open a folder and exit.
//!
//! Ownership is an exclusive lock on a per-user file, which the operating system releases when the
//! owner dies. The owner then listens on an endpoint only the current user can use (see the
//! transport modules). A launch that cannot reach the owner in time becomes a normal process
//! that neither listens nor forwards, so fx always opens.

mod protocol;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as transport;
#[cfg(windows)]
use windows as transport;

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use transport::{Address, Listener, Stream};

/// How long a launch tries to reach the first process before it opens on its own.
const FORWARD_TIMEOUT: Duration = Duration::from_secs(2);
const RETRY_PAUSE: Duration = Duration::from_millis(25);
/// Consecutive failed accepts after which the listener gives up.
const MAX_ACCEPT_FAILURES: u32 = 20;

/// A request to open a window, from a later launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// `None`: the start folder.
    pub folder: Option<PathBuf>,
}

/// What this launch is, given that it asked for single-instance mode.
pub enum Role {
    /// First process: owns the lock and receives requests.
    Primary(Primary),
    /// A running process took over the request; this one should exit.
    Forwarded,
    /// No usable owner or endpoint: run as a normal, independent process.
    Standalone,
}

type Waker = Box<dyn Fn() + Send + Sync>;

/// The requests that later launches send to this process.
pub struct Primary {
    requests: Receiver<Request>,
    waker: Arc<OnceLock<Waker>>,
    _lock: File,
}

impl Primary {
    /// Takes the requests that arrived since the last call.
    pub fn drain(&self) -> Vec<Request> {
        self.requests.try_iter().collect()
    }

    /// `wake` runs on the listener thread whenever a request arrives, so the UI can repaint.
    pub fn set_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.waker.set(Box::new(wake));
    }
}

/// Becomes the first process, or hands `folder` to the running one.
pub fn start(folder: Option<&Path>) -> Role {
    let Some(address) = Address::of_user() else {
        log::warn!("single instance: no per-user location, running standalone");
        return Role::Standalone;
    };
    start_at(&address, folder, FORWARD_TIMEOUT)
}

fn start_at(address: &Address, folder: Option<&Path>, timeout: Duration) -> Role {
    let lock = match take_lock(&address.lock_path()) {
        Ok(Some(lock)) => lock,
        Ok(None) => return forward_or_standalone(address, folder, timeout),
        Err(e) => {
            log::warn!("single instance: cannot use the lock file ({e}), running standalone");
            return Role::Standalone;
        }
    };
    match listen(lock, address) {
        Ok(primary) => Role::Primary(primary),
        Err(e) => {
            log::warn!("single instance: cannot listen ({e}), running standalone");
            Role::Standalone
        }
    }
}

/// `Ok(None)` when another process holds the lock.
fn take_lock(path: &Path) -> io::Result<Option<File>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn listen(lock: File, address: &Address) -> io::Result<Primary> {
    let mut listener = Listener::bind(address)?;
    let (sender, requests) = mpsc::channel();
    let waker = Arc::new(OnceLock::new());
    let wake = Arc::clone(&waker);
    thread::Builder::new()
        .name("fx-instance".into())
        .spawn(move || accept_loop(move || listener.accept(), sender, wake))?;
    Ok(Primary {
        requests,
        waker,
        _lock: lock,
    })
}

fn accept_loop(
    mut accept: impl FnMut() -> io::Result<Stream>,
    sender: Sender<Request>,
    waker: Arc<OnceLock<Waker>>,
) {
    let mut failures = 0;
    while failures < MAX_ACCEPT_FAILURES {
        let stream = match accept() {
            Ok(stream) => stream,
            Err(e) => {
                failures += 1;
                log::debug!("single instance: accept failed: {e}");
                thread::sleep(RETRY_PAUSE);
                continue;
            }
        };
        failures = 0;
        let (sender, waker) = (sender.clone(), Arc::clone(&waker));
        // One thread per client: a stalled one must not block the next launch.
        thread::spawn(move || serve(stream, &sender, &waker));
    }
    log::warn!("single instance: listener stopped");
}

fn serve(mut stream: Stream, sender: &Sender<Request>, waker: &OnceLock<Waker>) {
    let folder = match protocol::read_request(&mut stream) {
        Ok(folder) => folder,
        Err(e) => return log::debug!("single instance: bad request: {e}"),
    };
    if sender.send(Request { folder }).is_err() {
        return;
    }
    if let Some(wake) = waker.get() {
        wake();
    }
    if protocol::write_ack(&mut stream).is_ok() {
        transport::finish(&mut stream);
    }
}

fn forward_or_standalone(address: &Address, folder: Option<&Path>, timeout: Duration) -> Role {
    if forward(address, folder, timeout) {
        return Role::Forwarded;
    }
    log::warn!("single instance: the running process did not answer, running standalone");
    Role::Standalone
}

/// Sends the request on a helper thread, because reads on the transport cannot time out.
/// A helper still blocked on a hung process after `timeout` is left behind.
fn forward(address: &Address, folder: Option<&Path>, timeout: Duration) -> bool {
    let (done, answer) = mpsc::channel();
    let address = address.clone();
    let folder = folder.map(Path::to_path_buf);
    let deadline = Instant::now() + timeout;
    thread::spawn(move || {
        let _ = done.send(send(&address, folder.as_deref(), deadline));
    });
    answer.recv_timeout(timeout).is_ok_and(|sent| sent.is_ok())
}

/// Connects, retrying while the owner has not bound yet, then sends the request and waits for the acknowledgement.
fn send(address: &Address, folder: Option<&Path>, deadline: Instant) -> io::Result<()> {
    let mut stream = loop {
        match transport::connect(address) {
            Ok(stream) => break stream,
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(_) => thread::sleep(RETRY_PAUSE),
        }
    };
    protocol::write_request(&mut stream, folder)?;
    protocol::read_ack(&mut stream)
}

#[cfg(test)]
mod tests;
