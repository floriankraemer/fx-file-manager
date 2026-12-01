use super::*;
use crate::meta::{Right, Sid};
use std::cell::RefCell;
use std::collections::HashSet;

fn sid() -> Sid {
    Sid::from_bytes(&[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]).unwrap()
}

fn allowing(folder: bool) -> Dacl {
    plan(&Dacl::default(), &[DaclEdit::Add(sid())], folder)
}

/// Records writes instead of making them, so nothing outside the test is touched.
struct Fake {
    attributes: u32,
    dacl: Option<Dacl>,
    refused: HashSet<PathBuf>,
    writes: RefCell<Vec<(PathBuf, String)>>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            attributes: 0x20,
            dacl: Some(allowing(true)),
            refused: HashSet::new(),
            writes: RefCell::default(),
        }
    }
}

impl Fake {
    fn check(&self, path: &Path) -> io::Result<()> {
        match self.refused.contains(path) {
            true => Err(io::ErrorKind::PermissionDenied.into()),
            false => Ok(()),
        }
    }

    fn write(&self, path: &Path, what: String) -> io::Result<()> {
        self.check(path)?;
        self.writes.borrow_mut().push((path.to_path_buf(), what));
        Ok(())
    }

    fn written(&self, root: &Path) -> Vec<(String, String)> {
        let short = |path: &Path| {
            let relative = path.strip_prefix(root).unwrap();
            relative.to_string_lossy().replace('\\', "/")
        };
        let mut all: Vec<_> = self
            .writes
            .borrow()
            .iter()
            .map(|(path, what)| (short(path), what.clone()))
            .collect();
        all.sort();
        all
    }
}

impl WindowsStore for Fake {
    fn attributes(&self, path: &Path) -> io::Result<u32> {
        self.check(path).map(|()| self.attributes)
    }

    fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()> {
        self.write(path, format!("attributes {attributes:#x}"))
    }

    fn dacl(&self, _path: &Path) -> io::Result<(Option<Dacl>, bool)> {
        Ok((self.dacl.clone(), true))
    }

    fn set_dacl(&self, path: &Path, dacl: &Dacl, protected: bool) -> io::Result<()> {
        self.write(path, format!("acl {} {protected}", dacl.aces.len()))
    }
}

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("top/sub")).unwrap();
    fs::write(dir.path().join("top/sub/file"), b"x").unwrap();
    dir
}

fn apply(fake: &Fake, paths: &[PathBuf], change: &WindowsChange) -> ApplyReport {
    apply_windows_with(fake, paths, change, &WalkControl::default())
}

fn attributes(set: u32, clear: u32) -> WindowsChange {
    WindowsChange {
        attributes: ModeChange { set, clear },
        ..WindowsChange::default()
    }
}

fn edits(acl: Vec<DaclEdit>, replace_children: bool) -> WindowsChange {
    WindowsChange {
        acl,
        replace_children,
        ..WindowsChange::default()
    }
}

fn refuse_everyone() -> DaclEdit {
    DaclEdit::Grant {
        sid: sid(),
        allow: false,
        right: Right::Write,
        on: true,
    }
}

#[test]
fn a_change_is_empty_only_when_it_asks_nothing() {
    assert!(WindowsChange::default().is_empty());
    assert!(!attributes(1, 0).is_empty());
    assert!(!edits(vec![refuse_everyone()], false).is_empty());
    assert!(!edits(Vec::new(), true).is_empty());
}

#[test]
fn attributes_change_only_the_named_bits_and_only_when_different() {
    let dir = tree();
    let top = dir.path().join("top");
    let fake = Fake::default();
    let report = apply(&fake, std::slice::from_ref(&top), &attributes(0x2000, 0x20));
    assert_eq!((report.changed, report.failed), (1, 0));
    assert_eq!(
        fake.written(dir.path()),
        [("top".into(), "attributes 0x2000".into())]
    );
    let same = Fake::default();
    assert_eq!(apply(&same, &[top], &attributes(0x20, 0)).changed, 0);
    assert!(same.written(dir.path()).is_empty());
}

#[test]
fn the_access_list_is_planned_and_keeps_its_protection() {
    let dir = tree();
    let fake = Fake::default();
    let change = edits(vec![refuse_everyone()], false);
    let report = apply(&fake, &[dir.path().join("top")], &change);
    assert_eq!((report.changed, report.failed), (1, 0));
    assert_eq!(
        fake.written(dir.path()),
        [("top".into(), "acl 2 true".into())]
    );
}

#[test]
fn replacing_resets_everything_inside_but_not_the_folder() {
    let dir = tree();
    let fake = Fake::default();
    let report = apply(&fake, &[dir.path().join("top")], &edits(Vec::new(), true));
    assert_eq!((report.changed, report.failed), (2, 0));
    assert_eq!(
        fake.written(dir.path()),
        [
            ("top/sub".into(), "acl 0 false".into()),
            ("top/sub/file".into(), "acl 0 false".into()),
        ]
    );
}

#[test]
fn replacing_is_refused_when_nothing_would_be_inherited() {
    let dir = tree();
    for dacl in [None, Some(Dacl::default()), Some(allowing(false))] {
        let fake = Fake {
            dacl,
            ..Fake::default()
        };
        let report = apply(&fake, &[dir.path().join("top")], &edits(Vec::new(), true));
        assert_eq!(report.failed, 1);
        assert!(fake.written(dir.path()).is_empty());
    }
}

#[test]
fn failures_are_collected_and_the_rest_continues() {
    let dir = tree();
    let fake = Fake {
        refused: HashSet::from([dir.path().join("top/sub")]),
        ..Fake::default()
    };
    let paths = [dir.path().join("gone"), dir.path().join("top")];
    let report = apply(&fake, &paths, &edits(Vec::new(), true));
    assert_eq!((report.changed, report.failed), (1, 2));
    let (path, error) = report.first_failure.unwrap();
    assert_eq!(path, dir.path().join("gone"));
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(
        fake.written(dir.path()),
        [("top/sub/file".into(), "acl 0 false".into())]
    );
}

#[test]
fn a_missing_list_cannot_be_edited() {
    let dir = tree();
    let fake = Fake {
        dacl: None,
        ..Fake::default()
    };
    let change = edits(vec![refuse_everyone()], false);
    let report = apply(&fake, &[dir.path().join("top")], &change);
    assert_eq!(
        report.first_failure.unwrap().1.kind(),
        io::ErrorKind::Unsupported
    );
}

#[cfg(unix)]
#[test]
fn links_are_neither_followed_nor_given_a_list() {
    let dir = tree();
    let outside = tree();
    let link = dir.path().join("top/link");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();
    let fake = Fake::default();
    let report = apply(&fake, &[dir.path().join("top")], &edits(Vec::new(), true));
    assert_eq!((report.changed, report.failed), (2, 0));
    assert!(
        fake.written(dir.path())
            .iter()
            .all(|(p, _)| p != "top/link")
    );
    let change = edits(vec![refuse_everyone()], false);
    assert_eq!(apply(&Fake::default(), &[link], &change).failed, 1);
}

#[test]
fn a_cancelled_run_writes_nothing() {
    let dir = tree();
    let fake = Fake::default();
    let control = WalkControl::default();
    control.cancel();
    apply_windows_with(
        &fake,
        &[dir.path().join("top")],
        &attributes(1, 0),
        &control,
    );
    assert!(fake.written(dir.path()).is_empty());
}
