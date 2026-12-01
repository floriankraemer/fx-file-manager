use super::*;
use crate::meta::plist::tests::{ascii, list_of};
use std::cell::RefCell;
use std::collections::HashMap;

fn xattr(name: &str, value: &[u8]) -> Xattr {
    Xattr {
        name: name.into(),
        value: value.into(),
    }
}

#[test]
fn known_attributes_are_decoded_and_the_others_stay() {
    let mut xattrs = vec![
        xattr(QUARANTINE, b"0083;65a1b2c3;Safari;1234"),
        xattr(
            WHERE_FROMS,
            &list_of(&[ascii("https://a/b.zip"), ascii("")]),
        ),
        xattr(TAGS, &list_of(&[ascii("Work\n6"), ascii("Red")])),
        xattr("user.comment", b"hi"),
    ];
    let mut mac = MacMeta::default();
    mac.take_xattrs(&mut xattrs);
    assert_eq!(xattrs, [xattr("user.comment", b"hi")]);
    assert_eq!(mac.where_from, ["https://a/b.zip"]);
    assert_eq!(mac.tags, ["Work", "Red"]);
    let quarantine = mac.quarantine.unwrap();
    assert_eq!(quarantine.agent.as_deref(), Some("Safari"));
    let time = UNIX_EPOCH + Duration::from_secs(0x65a1_b2c3);
    assert_eq!(quarantine.time, Some(time));
}

#[test]
fn lists_that_cannot_be_decoded_stay_as_attributes() {
    let mut xattrs = vec![xattr(WHERE_FROMS, b"junk"), xattr(TAGS, b"bplist00")];
    let mut mac = MacMeta::default();
    mac.take_xattrs(&mut xattrs);
    assert_eq!(xattrs.len(), 2);
    assert!(mac.where_from.is_empty() && mac.tags.is_empty());
}

#[test]
fn a_malformed_download_mark_is_still_a_mark() {
    for value in [
        &b""[..],
        b"0083",
        b"0083;zz;",
        b"0083;0;",
        b"0083;ffffffffffffffffff",
        b"\xff\xfe",
    ] {
        assert_eq!(parse_quarantine(value), Quarantine::default(), "{value:?}");
    }
    let partial = parse_quarantine(b"0081;;curl\0");
    assert_eq!(partial.agent.as_deref(), Some("curl"));
    assert_eq!(partial.time, None);
}

#[test]
fn the_startup_volume_is_named_by_its_link() {
    let volumes = || {
        [("USB", "/Volumes/USB"), ("Macintosh HD", "/")]
            .map(|(name, to)| (name.to_owned(), PathBuf::from(to)))
            .into_iter()
    };
    let name = |point: &str| volume_name(Path::new(point), volumes());
    assert_eq!(name("/").as_deref(), Some("Macintosh HD"));
    assert_eq!(name("/Volumes/USB").as_deref(), Some("USB"));
    assert_eq!(volume_name(Path::new("/"), std::iter::empty()), None);
}

/// Flags by path; a path it does not know cannot be read, and `/denied` cannot be written.
struct Fake(RefCell<HashMap<PathBuf, u32>>);

impl FlagStore for Fake {
    fn flags(&self, path: &Path) -> io::Result<u32> {
        let known = self.0.borrow().get(path).copied();
        known.ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn set_flags(&self, path: &Path, flags: u32) -> io::Result<()> {
        if path == Path::new("/denied") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.borrow_mut().insert(path.into(), flags);
        Ok(())
    }
}

fn fake() -> Fake {
    let flags = [("/a", 0x40), ("/b", 0x40 | FLAG_HIDDEN), ("/denied", 0)];
    Fake(RefCell::new(
        flags.map(|(p, f)| (PathBuf::from(p), f)).into(),
    ))
}

#[test]
fn only_named_flags_change_and_failures_are_collected() {
    let store = fake();
    let paths = ["/a", "/b", "/gone", "/denied"].map(PathBuf::from);
    let change = ModeChange {
        set: FLAG_HIDDEN,
        clear: FLAG_LOCKED,
    };
    let report = apply_flags_with(&store, &paths, change, &WalkControl::default());
    assert_eq!((report.changed, report.failed), (1, 2));
    assert_eq!(report.first_failure.unwrap().0, Path::new("/gone"));
    assert_eq!(store.flags(&paths[0]).unwrap(), 0x40 | FLAG_HIDDEN);
    assert_eq!(store.flags(&paths[1]).unwrap(), 0x40 | FLAG_HIDDEN);
}

#[test]
fn a_cancelled_flag_change_touches_nothing() {
    let store = fake();
    let control = WalkControl::default();
    control.cancel();
    let change = ModeChange {
        set: FLAG_LOCKED,
        clear: 0,
    };
    let report = apply_flags_with(&store, &["/a".into()], change, &control);
    assert_eq!((report.changed, report.failed), (0, 0));
    assert_eq!(store.flags(Path::new("/a")).unwrap(), 0x40);
}
