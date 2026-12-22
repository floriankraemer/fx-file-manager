//! A fake UDisks2 on a peer-to-peer connection; no bus is involved.

use super::*;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;
use zbus::blocking::connection::Builder;
use zbus::zvariant::OwnedValue;

const BLOCK: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
const DRIVE: &str = "/org/freedesktop/UDisks2/drives/stick";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.UDisks2.Error")]
enum FakeError {
    NotMounted(String),
    DeviceBusy(String),
}

/// What the fake disk answers, and what was asked of it.
#[derive(Clone, Default)]
struct Disk {
    unmount_error: Option<fn() -> FakeError>,
    drive: &'static str,
    ejectable: bool,
    can_power_off: bool,
    calls: Arc<Mutex<Vec<&'static str>>>,
}

impl Disk {
    fn record(&self, call: &'static str) {
        self.calls.lock().unwrap().push(call);
    }
}

struct Manager(bool);
struct Filesystem(Disk);
struct Block(Disk);
struct Drive(Disk);

#[zbus::interface(name = "org.freedesktop.UDisks2.Manager")]
impl Manager {
    fn resolve_device(
        &self,
        _spec: HashMap<String, OwnedValue>,
        _options: HashMap<String, OwnedValue>,
    ) -> Vec<OwnedObjectPath> {
        let found = self.0.then(|| OwnedObjectPath::try_from(BLOCK).unwrap());
        found.into_iter().collect()
    }
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl Filesystem {
    fn unmount(&self, _options: HashMap<String, OwnedValue>) -> Result<(), FakeError> {
        self.0.record("Unmount");
        self.0.unmount_error.map_or(Ok(()), |error| Err(error()))
    }
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Block")]
impl Block {
    #[zbus(property)]
    fn drive(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(self.0.drive).unwrap()
    }
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl Drive {
    #[zbus(property)]
    fn ejectable(&self) -> bool {
        self.0.ejectable
    }

    #[zbus(property)]
    fn can_power_off(&self) -> bool {
        self.0.can_power_off
    }

    fn eject(&self, _options: HashMap<String, OwnedValue>) {
        self.0.record("Eject");
    }

    fn power_off(&self, _options: HashMap<String, OwnedValue>) {
        self.0.record("PowerOff");
    }
}

/// The service's end, which has to outlive the calls, and the client's.
fn serve(disk: &Disk, known: bool) -> (Connection, Connection) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let (filesystem, block, drive) = (
        Filesystem(disk.clone()),
        Block(disk.clone()),
        Drive(disk.clone()),
    );
    let server = thread::spawn(move || {
        Builder::async_io_unix_stream(ours)
            .server(zbus::Guid::generate())?
            .p2p()
            .serve_at("/org/freedesktop/UDisks2/Manager", Manager(known))?
            .serve_at(BLOCK, filesystem)?
            .serve_at(BLOCK, block)?
            .serve_at(DRIVE, drive)?
            .build()
    });
    let client = Builder::async_io_unix_stream(theirs).p2p().build().unwrap();
    (server.join().unwrap().unwrap(), client)
}

fn stick(ejectable: bool, can_power_off: bool) -> Disk {
    Disk {
        drive: DRIVE,
        ejectable,
        can_power_off,
        ..Disk::default()
    }
}

fn ejected(disk: &Disk) -> (Result<(), DeviceError>, Vec<&'static str>) {
    let (_server, client) = serve(disk, true);
    let result = eject_on(&client, "/dev/sdb1");
    (result, disk.calls.lock().unwrap().clone())
}

#[test]
fn unmounting_asks_the_filesystem() {
    let disk = stick(true, true);
    let (_server, client) = serve(&disk, true);
    unmount_on(&client, "/dev/sdb1").unwrap();
    assert_eq!(*disk.calls.lock().unwrap(), ["Unmount"]);
}

#[test]
fn an_unknown_device_is_named() {
    let (_server, client) = serve(&Disk::default(), false);
    let error = unmount_on(&client, "/dev/sdz").unwrap_err();
    assert_eq!(error.reason(), "/dev/sdz is not known to the disk service");
}

#[test]
fn the_reason_of_the_service_reaches_the_user() {
    let mut disk = stick(true, true);
    disk.unmount_error = Some(|| FakeError::DeviceBusy("target is busy".into()));
    let (result, calls) = ejected(&disk);
    assert_eq!(result.unwrap_err().reason(), "target is busy");
    assert_eq!(calls, ["Unmount"]);
}

#[test]
fn a_stick_is_ejected_or_powered_off_as_its_drive_allows() {
    assert_eq!(ejected(&stick(true, true)).1, ["Unmount", "Eject"]);
    assert_eq!(ejected(&stick(false, true)).1, ["Unmount", "PowerOff"]);
    assert_eq!(ejected(&stick(false, false)).1, ["Unmount"]);
}

#[test]
fn an_unmounted_stick_is_still_ejected() {
    let mut disk = stick(true, false);
    disk.unmount_error = Some(|| FakeError::NotMounted("not mounted".into()));
    let (result, calls) = ejected(&disk);
    result.unwrap();
    assert_eq!(calls, ["Unmount", "Eject"]);
}

#[test]
fn a_partition_without_a_drive_is_only_unmounted() {
    let mut disk = stick(true, true);
    disk.drive = NO_DRIVE;
    let (result, calls) = ejected(&disk);
    result.unwrap();
    assert_eq!(calls, ["Unmount"]);
}

#[test]
fn errors_without_a_sentence_are_still_reported() {
    let error = reason(zbus::Error::InvalidReply);
    assert_eq!(error.reason(), zbus::Error::InvalidReply.to_string());
}
