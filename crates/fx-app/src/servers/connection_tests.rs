use super::ConnectionState;
use super::connection::ConnectionManager;
use super::fixtures::{FakeDialer, FakeFs, sid, ssh};
use fx_core::{Caps, FileSystem};
use fx_remote::Secrets;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(60);

fn wake() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

fn manager(dialer: &Arc<FakeDialer>) -> ConnectionManager {
    ConnectionManager::new(Arc::clone(dialer) as _)
}

fn fake() -> Arc<FakeFs> {
    FakeFs::new(Caps::LOCAL)
}

/// Polls until a poll reports a change, returning the changed servers.
fn poll_until_changed(m: &mut ConnectionManager, keep_alive: Duration) -> Vec<fx_core::ServerId> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let changed = m.poll(keep_alive, &wake());
        if !changed.is_empty() {
            return changed;
        }
        assert!(Instant::now() < deadline, "no change within the deadline");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn connect(m: &mut ConnectionManager, id: &str) {
    m.begin_connect(&ssh(id), LONG, &wake());
    poll_until_changed(m, Duration::ZERO);
}

#[test]
fn a_connection_goes_live_after_the_dial() {
    let dialer = FakeDialer::new(fake());
    let mut m = manager(&dialer);
    m.begin_connect(&ssh("a"), LONG, &wake());
    assert_eq!(m.state(&sid("a")), ConnectionState::Connecting);
    assert_eq!(poll_until_changed(&mut m, Duration::ZERO), [sid("a")]);
    assert_eq!(m.state(&sid("a")), ConnectionState::Live);
    assert!(m.live(&sid("a")).is_some());
}

#[test]
fn an_unknown_server_is_disconnected_and_not_live() {
    let m = manager(&FakeDialer::new(fake()));
    assert_eq!(m.state(&sid("x")), ConnectionState::Disconnected);
    assert!(m.live(&sid("x")).is_none());
    assert!(m.live_attempt(&sid("x")).is_none());
}

#[test]
fn connecting_twice_dials_once() {
    let dialer = FakeDialer::new(fake());
    let mut m = manager(&dialer);
    connect(&mut m, "a");
    m.begin_connect(&ssh("a"), LONG, &wake());
    assert_eq!(dialer.dial_count(), 1);
}

#[test]
fn a_failed_dial_is_lost_with_the_reason() {
    let dialer = FakeDialer::new(fake());
    *dialer.failure.lock().unwrap() = Some("bad password".to_owned());
    let mut m = manager(&dialer);
    connect(&mut m, "a");
    let ConnectionState::Lost(reason) = m.state(&sid("a")) else {
        panic!("expected Lost");
    };
    assert!(reason.contains("bad password"), "{reason}");
    assert!(m.live(&sid("a")).is_none());
}

#[test]
fn a_dial_that_hangs_is_abandoned_after_the_timeout() {
    let dialer = FakeDialer::slow(fake(), Duration::from_millis(600));
    let mut m = manager(&dialer);
    m.begin_connect(&ssh("a"), Duration::from_millis(30), &wake());
    poll_until_changed(&mut m, Duration::ZERO);
    let ConnectionState::Lost(reason) = m.state(&sid("a")) else {
        panic!("expected Lost");
    };
    assert!(reason.contains("no answer"), "{reason}");
}

#[test]
fn the_answer_of_a_disconnected_attempt_is_dropped() {
    let dialer = FakeDialer::slow(fake(), Duration::from_millis(100));
    let mut m = manager(&dialer);
    m.begin_connect(&ssh("a"), LONG, &wake());
    m.disconnect(&sid("a"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(m.poll(Duration::ZERO, &wake()).is_empty());
    assert_eq!(m.state(&sid("a")), ConnectionState::Disconnected);
}

#[test]
fn a_failing_keep_alive_marks_the_connection_lost() {
    let fs = fake();
    fs.alive.store(false, Ordering::SeqCst);
    let mut m = manager(&FakeDialer::new(Arc::clone(&fs)));
    m.attach(&sid("a"), fs as Arc<dyn FileSystem>);
    m.poll(LONG, &wake());
    poll_until_changed(&mut m, LONG);
    assert!(matches!(m.state(&sid("a")), ConnectionState::Lost(_)));
    assert!(m.live(&sid("a")).is_none());
}

#[test]
fn keep_alive_repeats_while_the_connection_stays_up() {
    let fs = fake();
    let mut m = manager(&FakeDialer::new(Arc::clone(&fs)));
    m.attach(&sid("a"), Arc::clone(&fs) as Arc<dyn FileSystem>);
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs.keep_alives.load(Ordering::SeqCst) < 2 {
        assert!(Instant::now() < deadline, "keep-alive did not repeat");
        m.poll(Duration::from_millis(5), &wake());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(m.state(&sid("a")), ConnectionState::Live);
}

#[test]
fn a_zero_interval_turns_keep_alive_off() {
    let fs = fake();
    let mut m = manager(&FakeDialer::new(Arc::clone(&fs)));
    m.attach(&sid("a"), Arc::clone(&fs) as Arc<dyn FileSystem>);
    m.poll(Duration::ZERO, &wake());
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(fs.keep_alives.load(Ordering::SeqCst), 0);
}

#[test]
fn only_the_current_connection_can_be_marked_lost() {
    let fs = fake();
    let mut m = manager(&FakeDialer::new(Arc::clone(&fs)));
    m.attach(&sid("a"), Arc::clone(&fs) as Arc<dyn FileSystem>);
    let (_, old) = m.live_attempt(&sid("a")).unwrap();
    m.attach(&sid("a"), fs as Arc<dyn FileSystem>);
    assert!(!m.mark_lost(&sid("a"), old, "late error"));
    assert_eq!(m.state(&sid("a")), ConnectionState::Live);
    let (_, current) = m.live_attempt(&sid("a")).unwrap();
    assert!(m.mark_lost(&sid("a"), current, "dropped"));
    assert_eq!(
        m.state(&sid("a")),
        ConnectionState::Lost("dropped".to_owned())
    );
    assert!(!m.mark_lost(&sid("a"), current, "again"));
    assert!(!m.mark_lost(&sid("nobody"), current, "x"));
}

#[test]
fn a_forgotten_server_never_gets_an_old_attempt_back() {
    let fs = fake();
    let mut m = manager(&FakeDialer::new(Arc::clone(&fs)));
    m.attach(&sid("a"), Arc::clone(&fs) as Arc<dyn FileSystem>);
    let (_, first) = m.live_attempt(&sid("a")).unwrap();
    m.forget(&sid("a"));
    m.attach(&sid("a"), fs as Arc<dyn FileSystem>);
    let (_, second) = m.live_attempt(&sid("a")).unwrap();
    assert_ne!(first, second);
}

#[test]
fn entered_secrets_reach_the_next_dial_only() {
    let dialer = FakeDialer::new(fake());
    let mut m = manager(&dialer);
    m.stage_secrets(&sid("a"), &Secrets::new().with("password", "hunter2"));
    connect(&mut m, "a");
    m.disconnect(&sid("a"));
    connect(&mut m, "a");
    let seen = dialer.entered.lock().unwrap();
    assert_eq!(seen[0].get("password"), Some("hunter2"));
    assert!(seen[1].is_blank());
}

#[test]
fn staging_blank_values_keeps_the_earlier_ones() {
    let dialer = FakeDialer::new(fake());
    let mut m = manager(&dialer);
    m.stage_secrets(&sid("a"), &Secrets::new().with("password", "one"));
    m.stage_secrets(&sid("a"), &Secrets::new().with("password", ""));
    connect(&mut m, "a");
    assert_eq!(
        dialer.entered.lock().unwrap()[0].get("password"),
        Some("one")
    );
}

#[test]
fn forgetting_a_server_clears_its_staged_secrets() {
    let dialer = FakeDialer::new(fake());
    let mut m = manager(&dialer);
    m.stage_secrets(&sid("a"), &Secrets::new().with("password", "x"));
    m.forget(&sid("a"));
    connect(&mut m, "a");
    assert!(dialer.entered.lock().unwrap()[0].is_blank());
}
