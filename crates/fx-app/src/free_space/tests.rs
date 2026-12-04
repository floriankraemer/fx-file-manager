use super::*;
use std::time::Instant;

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn a_drive_is_not_probed_twice_within_the_interval() {
    let mut throttle = Throttle::default();
    let now = Instant::now();
    let drives = paths(&["/a"]);
    assert_eq!(throttle.take_due(&drives, now), drives);
    throttle.finish(Path::new("/a"));
    assert!(
        throttle
            .take_due(&drives, now + Duration::from_secs(4))
            .is_empty()
    );
    assert_eq!(throttle.take_due(&drives, now + MIN_PROBE_INTERVAL), drives);
}

#[test]
fn a_drive_is_not_probed_again_while_its_probe_is_still_running() {
    let mut throttle = Throttle::default();
    let now = Instant::now();
    let drives = paths(&["/a"]);
    throttle.take_due(&drives, now);
    assert!(
        throttle
            .take_due(&drives, now + Duration::from_secs(60))
            .is_empty()
    );
    throttle.finish(Path::new("/a"));
    assert_eq!(
        throttle.take_due(&drives, now + Duration::from_secs(60)),
        drives
    );
}

#[test]
fn a_reset_allows_an_immediate_new_probe_even_of_a_running_one() {
    let mut throttle = Throttle::default();
    let now = Instant::now();
    let drives = paths(&["/a", "/b"]);
    throttle.take_due(&drives, now);
    throttle.reset();
    assert_eq!(throttle.take_due(&drives, now), drives);
}

#[test]
fn a_path_belongs_to_its_deepest_drive_once() {
    let drives = paths(&["/", "/mnt", "/mnt/usb"]);
    let held = drives_holding(
        &drives,
        &paths(&["/mnt/usb/a", "/mnt/usb/b", "/mnt/x", "/home/me"]),
    );
    assert_eq!(held, paths(&["/mnt/usb", "/mnt", "/"]));
    assert!(drives_holding(&paths(&["/mnt"]), &paths(&["/home"])).is_empty());
}

fn no_wake() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

fn drain_until_idle(space: &mut FreeSpace) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !space.throttle.running.is_empty() {
        assert!(Instant::now() < deadline, "the probe did not answer");
        space.drain();
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_probe_always_answers_even_when_the_volume_cannot_be_measured() {
    let dir = tempfile::tempdir().unwrap();
    let mut space = FreeSpace::new();
    space.probe(&[dir.path().to_path_buf()], &no_wake());
    assert!(!space.throttle.running.is_empty());
    drain_until_idle(&mut space);
}

#[test]
fn a_probe_of_a_drive_within_the_interval_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let drives = [dir.path().to_path_buf()];
    let mut space = FreeSpace::new();
    space.probe(&drives, &no_wake());
    drain_until_idle(&mut space);
    space.probe(&drives, &no_wake());
    assert!(space.throttle.running.is_empty());
}

#[test]
fn a_reset_drops_the_answers_of_probes_still_running() {
    let dir = tempfile::tempdir().unwrap();
    let mut space = FreeSpace::new();
    space.probe(&[dir.path().to_path_buf()], &no_wake());
    space.reset();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!space.drain());
    assert!(space.get(dir.path()).is_none());
}

#[test]
fn storing_reports_a_change_only_when_the_measurement_differs() {
    let drive = PathBuf::from("/d");
    let info = SpaceInfo { total: 10, free: 5 };
    let mut space = FreeSpace::new();
    assert!(space.store(drive.clone(), Some(info)));
    assert!(!space.store(drive.clone(), Some(info)));
    assert_eq!(space.get(&drive), Some(info));
    assert!(space.store(drive.clone(), None));
    assert!(space.get(&drive).is_none());
}

#[test]
fn drives_that_left_the_sidebar_lose_their_measurement() {
    let (keep, gone) = (PathBuf::from("/keep"), PathBuf::from("/gone"));
    let info = SpaceInfo { total: 10, free: 5 };
    let mut space = FreeSpace::new();
    space.store(keep.clone(), Some(info));
    space.store(gone.clone(), Some(info));
    space.set_drives(vec![keep.clone()]);
    assert!(space.get(&keep).is_some());
    assert!(space.get(&gone).is_none());
    assert_eq!(space.drives(), [keep]);
}
