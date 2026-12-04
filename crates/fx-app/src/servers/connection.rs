//! One pooled connection per server, shared by every tab and transfer that uses it.

use fx_core::{FileSystem, FsError, FsResult, ServerId};
use fx_remote::{ServerProfile, connect, load_secrets};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// Opens a connection. Blocking; always called on a worker thread. Replaceable so tests need no server.
pub trait Dialer: Send + Sync {
    fn dial(&self, profile: &ServerProfile) -> FsResult<Arc<dyn FileSystem>>;
}

/// Reads the secrets from the OS keychain and asks the provider registry for a connection.
pub(crate) struct KeychainDialer;

impl Dialer for KeychainDialer {
    fn dial(&self, profile: &ServerProfile) -> FsResult<Arc<dyn FileSystem>> {
        let secrets = load_secrets(profile).map_err(|e| FsError::Auth(e.to_string()))?;
        connect(profile, &secrets)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Live,
    /// The connection dropped or an attempt failed; the text says why, for the banner's Details.
    Lost(String),
}

struct Entry {
    state: ConnectionState,
    fs: Option<Arc<dyn FileSystem>>,
    /// Bumped on every connect and disconnect; answers of older attempts are dropped.
    attempt: u64,
    next_keep_alive: Instant,
    keep_alive_running: bool,
}

impl Entry {
    fn new() -> Self {
        Self {
            state: ConnectionState::Disconnected,
            fs: None,
            attempt: 0,
            next_keep_alive: Instant::now(),
            keep_alive_running: false,
        }
    }
}

enum Event {
    Connected {
        server: ServerId,
        attempt: u64,
        result: FsResult<Arc<dyn FileSystem>>,
    },
    KeepAlive {
        server: ServerId,
        attempt: u64,
        result: FsResult<()>,
    },
}

pub(crate) struct ConnectionManager {
    dialer: Arc<dyn Dialer>,
    entries: HashMap<ServerId, Entry>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl ConnectionManager {
    pub(crate) fn new(dialer: Arc<dyn Dialer>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            dialer,
            entries: HashMap::new(),
            tx,
            rx,
        }
    }

    pub(crate) fn state(&self, server: &ServerId) -> ConnectionState {
        self.entries
            .get(server)
            .map_or(ConnectionState::Disconnected, |entry| entry.state.clone())
    }

    /// The connection, only while it is live.
    pub(crate) fn live(&self, server: &ServerId) -> Option<Arc<dyn FileSystem>> {
        self.entries.get(server)?.fs.clone()
    }

    /// Starts connecting unless a connection is live or being made. The result arrives through [`poll`](Self::poll).
    pub(crate) fn begin_connect(
        &mut self,
        profile: &ServerProfile,
        timeout: Duration,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        let entry = self
            .entries
            .entry(profile.id.clone())
            .or_insert_with(Entry::new);
        if matches!(
            entry.state,
            ConnectionState::Live | ConnectionState::Connecting
        ) {
            return;
        }
        entry.attempt += 1;
        entry.state = ConnectionState::Connecting;
        let (server, attempt) = (profile.id.clone(), entry.attempt);
        let (dialer, tx, wake) = (Arc::clone(&self.dialer), self.tx.clone(), Arc::clone(wake));
        let profile = profile.clone();
        thread::spawn(move || {
            let result = dial_within(dialer, profile, timeout);
            let _ = tx.send(Event::Connected {
                server,
                attempt,
                result,
            });
            wake();
        });
    }

    /// Makes a connection that needs no dialing live, such as a portable device.
    pub(crate) fn attach(&mut self, server: &ServerId, fs: Arc<dyn FileSystem>) {
        let entry = self
            .entries
            .entry(server.clone())
            .or_insert_with(Entry::new);
        entry.attempt += 1;
        entry.fs = Some(fs);
        entry.state = ConnectionState::Live;
    }

    pub(crate) fn disconnect(&mut self, server: &ServerId) {
        if let Some(entry) = self.entries.get_mut(server) {
            entry.attempt += 1;
            entry.fs = None;
            entry.state = ConnectionState::Disconnected;
        }
    }

    pub(crate) fn forget(&mut self, server: &ServerId) {
        self.entries.remove(server);
    }

    /// Marks a live connection lost after an operation on it failed with a connection error.
    pub(crate) fn mark_lost(&mut self, server: &ServerId, reason: &str) -> bool {
        let Some(entry) = self.entries.get_mut(server) else {
            return false;
        };
        if entry.state != ConnectionState::Live {
            return false;
        }
        entry.fs = None;
        entry.state = ConnectionState::Lost(reason.to_owned());
        true
    }

    /// Applies finished connects and keep-alives and starts due keep-alives (`keep_alive` zero turns them off).
    /// Returns the servers whose state changed.
    pub(crate) fn poll(
        &mut self,
        keep_alive: Duration,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) -> Vec<ServerId> {
        let mut changed = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            let server = match event {
                Event::Connected {
                    server,
                    attempt,
                    result,
                } => self
                    .apply_connected(&server, attempt, result, keep_alive)
                    .then_some(server),
                Event::KeepAlive {
                    server,
                    attempt,
                    result,
                } => self
                    .apply_keep_alive(&server, attempt, result)
                    .then_some(server),
            };
            changed.extend(server);
        }
        self.start_keep_alives(keep_alive, wake);
        changed
    }

    fn apply_connected(
        &mut self,
        server: &ServerId,
        attempt: u64,
        result: FsResult<Arc<dyn FileSystem>>,
        keep_alive: Duration,
    ) -> bool {
        let Some(entry) = self
            .entries
            .get_mut(server)
            .filter(|e| e.attempt == attempt)
        else {
            return false;
        };
        match result {
            Ok(fs) => {
                entry.fs = Some(fs);
                entry.state = ConnectionState::Live;
                entry.next_keep_alive = Instant::now() + keep_alive;
            }
            Err(err) => entry.state = ConnectionState::Lost(err.to_string()),
        }
        true
    }

    fn apply_keep_alive(&mut self, server: &ServerId, attempt: u64, result: FsResult<()>) -> bool {
        let Some(entry) = self
            .entries
            .get_mut(server)
            .filter(|e| e.attempt == attempt)
        else {
            return false;
        };
        entry.keep_alive_running = false;
        let Err(err) = result else {
            return false;
        };
        entry.fs = None;
        entry.state = ConnectionState::Lost(err.to_string());
        true
    }

    fn start_keep_alives(&mut self, every: Duration, wake: &Arc<dyn Fn() + Send + Sync>) {
        if every.is_zero() {
            return;
        }
        let now = Instant::now();
        for (server, entry) in &mut self.entries {
            let due = now >= entry.next_keep_alive && !entry.keep_alive_running;
            let Some(fs) = entry.fs.clone().filter(|_| due) else {
                continue;
            };
            entry.keep_alive_running = true;
            entry.next_keep_alive = now + every;
            let probe = KeepAliveProbe {
                server: server.clone(),
                attempt: entry.attempt,
                tx: self.tx.clone(),
                wake: Arc::clone(wake),
            };
            thread::spawn(move || probe.run(fs.as_ref()));
        }
    }
}

struct KeepAliveProbe {
    server: ServerId,
    attempt: u64,
    tx: Sender<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl KeepAliveProbe {
    /// Only a failure needs the UI to repaint.
    fn run(self, fs: &dyn FileSystem) {
        let result = fs.keep_alive();
        let failed = result.is_err();
        let _ = self.tx.send(Event::KeepAlive {
            server: self.server,
            attempt: self.attempt,
            result,
        });
        if failed {
            (self.wake)();
        }
    }
}

/// A provider can hang while connecting; the attempt is abandoned after `timeout` and its late result dropped.
fn dial_within(
    dialer: Arc<dyn Dialer>,
    profile: ServerProfile,
    timeout: Duration,
) -> FsResult<Arc<dyn FileSystem>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(dialer.dial(&profile));
    });
    rx.recv_timeout(timeout).unwrap_or_else(|_| {
        Err(FsError::Connection(format!(
            "no answer within {} seconds",
            timeout.as_secs()
        )))
    })
}
