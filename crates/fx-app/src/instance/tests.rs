use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const SHORT: Duration = Duration::from_millis(300);

fn address(dir: &Path) -> Address {
    #[cfg(unix)]
    return Address(dir.join("fx-instance.sock"));
    #[cfg(windows)]
    return Address::for_test(dir);
}

fn primary(role: Role) -> Primary {
    match role {
        Role::Primary(primary) => primary,
        Role::Forwarded => panic!("expected the primary, got a forwarded launch"),
        Role::Standalone => panic!("expected the primary, got a standalone launch"),
    }
}

fn wait_for(primary: &Primary, count: usize) -> Vec<Request> {
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while got.len() < count && Instant::now() < deadline {
        got.extend(primary.drain());
        thread::sleep(Duration::from_millis(10));
    }
    got
}

#[test]
fn the_first_launch_becomes_primary_and_the_second_forwards_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let first = primary(start_at(&address, None, SHORT));
    let folder = Path::new("/tmp/some folder");
    let second = start_at(&address, Some(folder), FORWARD_TIMEOUT);
    assert!(matches!(second, Role::Forwarded));
    let requests = wait_for(&first, 1);
    assert_eq!(
        requests,
        vec![Request {
            folder: Some(folder.to_path_buf())
        }]
    );
}

#[test]
fn a_launch_without_folder_forwards_none() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let first = primary(start_at(&address, None, SHORT));
    assert!(matches!(
        start_at(&address, None, FORWARD_TIMEOUT),
        Role::Forwarded
    ));
    assert_eq!(wait_for(&first, 1), vec![Request { folder: None }]);
}

#[test]
fn the_waker_runs_for_every_request() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let first = primary(start_at(&address, None, SHORT));
    let woken = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&woken);
    first.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    assert!(matches!(
        start_at(&address, None, FORWARD_TIMEOUT),
        Role::Forwarded
    ));
    assert!(matches!(
        start_at(&address, None, FORWARD_TIMEOUT),
        Role::Forwarded
    ));
    assert_eq!(wait_for(&first, 2).len(), 2);
    assert_eq!(woken.load(Ordering::SeqCst), 2);
}

#[test]
fn simultaneous_launches_leave_exactly_one_primary() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let launches: Vec<_> = (0..6)
        .map(|_| {
            let address = address.clone();
            thread::spawn(move || start_at(&address, None, FORWARD_TIMEOUT))
        })
        .collect();
    let roles: Vec<Role> = launches.into_iter().map(|t| t.join().unwrap()).collect();
    let primaries = roles
        .iter()
        .filter(|r| matches!(r, Role::Primary(_)))
        .count();
    let forwarded = roles
        .iter()
        .filter(|r| matches!(r, Role::Forwarded))
        .count();
    assert_eq!((primaries, forwarded), (1, 5));
}

/// A Windows pipe only goes away with its process, which a test cannot end; the lock is covered by the other tests.
#[cfg(unix)]
#[test]
fn after_the_primary_is_gone_the_next_launch_takes_over() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    drop(primary(start_at(&address, None, SHORT)));
    // A child process that another test starts holds a copy of the lock file until it runs its program.
    let taken_over = (0..20).any(|_| matches!(start_at(&address, None, SHORT), Role::Primary(_)));
    assert!(taken_over, "stale endpoint must be replaced");
}

#[test]
fn a_hung_primary_does_not_stop_fx_from_opening() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let _lock = take_lock(&address.lock_path()).unwrap().unwrap();
    let _silent = Listener::bind(&address).unwrap();
    let began = Instant::now();
    let role = start_at(&address, None, SHORT);
    assert!(matches!(role, Role::Standalone));
    assert!(began.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_lock_holder_without_endpoint_leads_to_standalone() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let _lock = take_lock(&address.lock_path()).unwrap().unwrap();
    assert!(matches!(start_at(&address, None, SHORT), Role::Standalone));
}

#[test]
fn a_lock_file_that_cannot_be_opened_leads_to_standalone() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    // The lock path of a test address on Windows lies in the same directory, so this works everywhere.
    fs::create_dir_all(address.lock_path()).unwrap();
    assert!(matches!(start_at(&address, None, SHORT), Role::Standalone));
}

#[test]
fn a_listener_that_only_fails_gives_up() {
    let (sender, requests) = mpsc::channel();
    let mut attempts = 0;
    accept_loop(
        || {
            attempts += 1;
            Err(io::Error::other("no"))
        },
        sender,
        Arc::default(),
    );
    assert_eq!(attempts, MAX_ACCEPT_FAILURES);
    assert!(requests.try_recv().is_err());
}

#[cfg(unix)]
#[test]
fn an_endpoint_that_cannot_be_bound_leads_to_standalone() {
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    fs::create_dir(&address.0).unwrap();
    assert!(matches!(start_at(&address, None, SHORT), Role::Standalone));
}

#[cfg(unix)]
#[test]
fn a_request_nobody_waits_for_any_more_is_not_acknowledged() {
    let (mut client, server) = Stream::pair().unwrap();
    protocol::write_request(&mut client, None).unwrap();
    let (sender, requests) = mpsc::channel();
    drop(requests);
    serve(server, &sender, &OnceLock::new());
    assert!(protocol::read_ack(&mut client).is_err());
}

#[cfg(unix)]
#[test]
fn the_user_address_is_an_absolute_socket_path_with_a_lock_beside_it() {
    let Some(address) = Address::of_user() else {
        return;
    };
    assert!(address.0.ends_with("fx-instance.sock"), "{address:?}");
    assert!(address.lock_path().ends_with("fx-instance.lock"));
}

#[cfg(unix)]
#[test]
fn the_endpoint_is_restricted_to_the_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let _first = primary(start_at(&address, None, SHORT));
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&address.0), 0o600);
    assert_eq!(mode(dir.path()), 0o700);
}

#[cfg(unix)]
#[test]
fn garbage_from_a_client_is_ignored_and_the_listener_keeps_working() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let address = address(dir.path());
    let first = primary(start_at(&address, None, SHORT));
    let mut rogue = transport::connect(&address).unwrap();
    rogue.write_all(&[0xff; 16]).unwrap();
    drop(rogue);
    assert!(matches!(
        start_at(&address, None, FORWARD_TIMEOUT),
        Role::Forwarded
    ));
    assert_eq!(wait_for(&first, 1).len(), 1);
}
