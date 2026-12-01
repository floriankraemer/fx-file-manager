use super::*;
use crate::meta::ModeChange;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

// Never pass a path outside the test's own temp folder to anything that writes, not even to see it
// refused: a mutant of such a test on `/` once walked the real file system. Who may change what is
// tested through the pure `Identity::may_change`.

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

fn bits(set: u32, clear: u32) -> PermissionChange {
    PermissionChange {
        mode: ModeChange { set, clear },
        ..PermissionChange::default()
    }
}

fn recursive(set: u32, clear: u32) -> PermissionChange {
    PermissionChange {
        recursive: true,
        ..bits(set, clear)
    }
}

fn run(path: &Path, change: PermissionChange) -> ApplyReport {
    apply_permissions(&[path.to_path_buf()], &change, &WalkControl::default())
}

/// `root/{a, sub/b}` with folders 0755 and files 0644.
fn tree() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    fs::create_dir_all(root.join("sub")).unwrap();
    for file in ["a", "sub/b"] {
        fs::write(root.join(file), b"").unwrap();
        set_mode(&root.join(file), 0o644);
    }
    set_mode(&root, 0o755);
    set_mode(&root.join("sub"), 0o755);
    (dir, root)
}

#[test]
fn only_the_changed_bits_are_written_to_each_entry() {
    let (_dir, root) = tree();
    let paths = [root.join("a"), root.join("sub")];
    let report = apply_permissions(&paths, &bits(0o020, 0o004), &WalkControl::default());
    assert_eq!((report.changed, report.failed), (2, 0));
    assert_eq!((mode(&paths[0]), mode(&paths[1])), (0o660, 0o771));
    assert_eq!(mode(&root.join("sub/b")), 0o644, "not recursive");
}

#[test]
fn special_bits_can_be_set_and_cleared() {
    let (_dir, root) = tree();
    assert_eq!(run(&root, bits(0o1000, 0)).changed, 1);
    assert_eq!(mode(&root), 0o1755);
    assert_eq!(run(&root.join("a"), bits(0o4100, 0)).changed, 1);
    assert_eq!(mode(&root.join("a")), 0o4744);
    run(&root, bits(0, 0o1000));
    assert_eq!(mode(&root), 0o755);
}

#[test]
fn recursion_reaches_everything_inside() {
    let (_dir, root) = tree();
    let report = run(&root, recursive(0o020, 0));
    assert_eq!((report.changed, report.failed), (4, 0));
    assert_eq!(mode(&root), 0o775);
    assert_eq!(mode(&root.join("sub")), 0o775);
    assert_eq!(mode(&root.join("sub/b")), 0o664);
}

#[test]
fn entries_already_as_asked_are_not_counted() {
    let (_dir, root) = tree();
    let report = run(&root, recursive(0o400, 0));
    assert_eq!((report.changed, report.failed), (0, 0));
}

#[test]
fn symlinks_are_never_followed() {
    let (dir, root) = tree();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("f"), b"").unwrap();
    set_mode(&outside, 0o700);
    set_mode(&outside.join("f"), 0o600);
    symlink(&outside, root.join("to_dir")).unwrap();
    symlink(outside.join("f"), root.join("sub/to_file")).unwrap();
    symlink("nowhere", root.join("dangling")).unwrap();
    let report = run(&root, recursive(0o077, 0));
    assert_eq!((report.changed, report.failed), (4, 0));
    assert_eq!((mode(&outside), mode(&outside.join("f"))), (0o700, 0o600));
}

#[test]
fn a_selected_symlink_leaves_its_target_alone() {
    let (_dir, root) = tree();
    let link = root.join("link");
    symlink(root.join("sub"), &link).unwrap();
    let report = run(&link, recursive(0o077, 0));
    assert_eq!((report.changed, report.failed), (0, 0));
    assert_eq!(mode(&root.join("sub")), 0o755);
    assert_eq!(mode(&root.join("sub/b")), 0o644);
}

#[test]
fn the_symlink_safe_chmod_never_reaches_the_target() {
    let (_dir, root) = tree();
    let link = root.join("link");
    symlink(root.join("a"), &link).unwrap();
    let name = CString::new(link.as_os_str().as_bytes()).unwrap();
    let result = chmod(CWD, &name, 0o777);
    // Linux refuses links; macOS writes the link's own, unused mode.
    assert_eq!(result.is_err(), cfg!(target_os = "linux"));
    assert_eq!(mode(&root.join("a")), 0o644);
}

#[test]
fn a_symlink_where_a_folder_was_is_not_opened() {
    let (_dir, root) = tree();
    let link = root.join("link");
    symlink(root.join("sub"), &link).unwrap();
    let name = CString::new(link.as_os_str().as_bytes()).unwrap();
    assert!(open_folder(CWD, &name).is_err());
}

#[test]
fn granting_access_to_a_locked_folder_reaches_its_content() {
    let (_dir, root) = tree();
    set_mode(&root.join("sub"), 0o000);
    let report = run(&root, recursive(0o700, 0));
    assert_eq!(report.failed, 0);
    assert_eq!(mode(&root.join("sub")), 0o700);
    assert_eq!(mode(&root.join("sub/b")), 0o644);
}

#[test]
fn taking_access_away_happens_after_the_content() {
    let (_dir, root) = tree();
    let report = run(&root, recursive(0, 0o500));
    let modes = (mode(&root), report.failed, report.changed);
    set_mode(&root, 0o700);
    set_mode(&root.join("sub"), 0o700);
    assert_eq!(modes, (0o255, 0, 4));
    assert_eq!(mode(&root.join("sub/b")), 0o244);
}

#[test]
fn a_folder_that_cannot_be_read_is_reported_and_the_rest_changed() {
    let (_dir, root) = tree();
    let locked = root.join("sub");
    set_mode(&locked, 0o000);
    let report = run(&root, recursive(0o002, 0));
    let after = mode(&locked);
    set_mode(&locked, 0o755);
    if is_root() {
        return;
    }
    assert_eq!((report.changed, report.failed), (3, 1));
    assert_eq!(after, 0o002);
    let (path, error) = report.first_failure.unwrap();
    assert_eq!(path, locked);
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn missing_and_unnameable_paths_are_failures_and_others_still_change() {
    let (_dir, root) = tree();
    let paths = [root.join("gone"), root.join("nul\0byte"), root.join("a")];
    let report = apply_permissions(&paths, &bits(0o002, 0), &WalkControl::default());
    assert_eq!((report.changed, report.failed), (1, 2));
    let (path, error) = report.first_failure.unwrap();
    assert_eq!(path, paths[0]);
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn granting_keeps_the_bits_a_folder_already_has() {
    let (_dir, root) = tree();
    set_mode(&root.join("sub"), 0o500);
    let report = run(&root, recursive(0o700, 0));
    assert_eq!(report.failed, 0);
    assert_eq!(mode(&root.join("sub/b")), 0o644);
}

#[test]
fn a_group_change_drops_set_id_bits_nobody_asked_for() {
    let (_dir, root) = tree();
    let file = root.join("a");
    set_mode(&file, 0o4755);
    let Some(group) = other_group(gid(&file)) else {
        return;
    };
    let change = PermissionChange {
        group: Some(group),
        ..bits(0o400, 0)
    };
    assert_eq!(run(&file, change).failed, 0);
    assert_eq!((gid(&file), mode(&file)), (group, 0o755));
}

#[test]
fn a_cancelled_run_changes_nothing() {
    let (_dir, root) = tree();
    let control = WalkControl::default();
    control.cancel();
    let report = apply_permissions(std::slice::from_ref(&root), &recursive(0o077, 0), &control);
    assert_eq!((report.changed, report.failed), (0, 0));
    assert_eq!(mode(&root), 0o755);
}

/// A group of the user other than the one new files get, if there is one.
fn other_group(current: u32) -> Option<u32> {
    let groups = rustix::process::getgroups().ok()?;
    groups.iter().map(|g| g.as_raw()).find(|&g| g != current)
}

fn gid(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().gid()
}

#[test]
fn the_group_is_changed_on_entries_and_links_but_not_on_link_targets() {
    let (dir, root) = tree();
    let outside = dir.path().join("outside");
    fs::write(&outside, b"").unwrap();
    symlink(&outside, root.join("link")).unwrap();
    let before = gid(&outside);
    let Some(group) = other_group(before) else {
        return;
    };
    let change = PermissionChange {
        group: Some(group),
        recursive: true,
        ..PermissionChange::default()
    };
    let report = run(&root, change);
    assert_eq!((report.changed, report.failed), (5, 0));
    assert_eq!(gid(&root.join("sub/b")), group);
    assert_eq!(gid(&root.join("link")), group);
    assert_eq!(gid(&outside), before);
    assert_eq!(run(&root, change).changed, 0, "already there");
}

#[test]
fn asked_special_bits_survive_a_group_change() {
    let (_dir, root) = tree();
    let file = root.join("a");
    set_mode(&file, 0o6755);
    let Some(group) = other_group(gid(&file)) else {
        return;
    };
    let change = PermissionChange {
        group: Some(group),
        ..bits(0o4020, 0)
    };
    assert_eq!(run(&file, change).failed, 0);
    assert_eq!((gid(&file), mode(&file)), (group, 0o4775));
}

#[test]
fn a_group_the_user_is_not_in_is_refused() {
    let (_dir, root) = tree();
    if is_root() {
        return;
    }
    let change = PermissionChange {
        group: Some(u32::MAX - 7),
        ..bits(0o002, 0)
    };
    let report = run(&root, change);
    assert_eq!((report.changed, report.failed), (0, 1));
    assert_eq!(mode(&root), 0o755, "nothing is written after the refusal");
}

#[test]
fn recursion_makes_no_file_executable_that_was_not() {
    let (_dir, root) = tree();
    set_mode(&root.join("sub/b"), 0o744);
    set_mode(&root.join("sub"), 0o600);
    let report = run(&root, recursive(0o111, 0));
    assert_eq!(report.failed, 0);
    assert_eq!(mode(&root.join("a")), 0o644);
    assert_eq!(mode(&root.join("sub")), 0o711);
    assert_eq!(mode(&root.join("sub/b")), 0o755);
}

#[test]
fn a_selected_file_becomes_executable_as_asked() {
    let (_dir, root) = tree();
    run(&root.join("a"), recursive(0o111, 0));
    assert_eq!(mode(&root.join("a")), 0o755);
}

#[test]
fn only_unasked_set_id_bits_are_dropped() {
    let none = ModeChange::default();
    assert_eq!(without_old_set_id(0o7755, none), 0o1755);
    let setgid = ModeChange {
        set: 0o2000,
        clear: 0,
    };
    assert_eq!(without_old_set_id(0o6755, setgid), 0o2755);
    assert_eq!(without_old_set_id(0o644, none), 0o644);
}

#[test]
fn a_folder_keeps_its_set_id_bits_with_a_new_group() {
    let (_dir, root) = tree();
    let folder = root.join("sub");
    set_mode(&folder, 0o2755);
    let Some(group) = other_group(gid(&folder)) else {
        return;
    };
    let change = PermissionChange {
        group: Some(group),
        ..bits(0o020, 0)
    };
    assert_eq!(run(&folder, change).failed, 0);
    assert_eq!((gid(&folder), mode(&folder)), (group, 0o2775));
}

/// `root/d/d/…` with `levels` folders below the root.
fn chain(levels: usize) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let deepest = (0..levels).fold(root.clone(), |path, _| path.join("d"));
    fs::create_dir_all(&deepest).unwrap();
    fs::write(deepest.join("f"), b"").unwrap();
    set_mode(&deepest.join("f"), 0o644);
    (dir, root, deepest.join("f"))
}

#[test]
fn recursion_reaches_content_at_the_depth_limit() {
    let (_dir, root, deepest) = chain(MAX_DEPTH - 1);
    let report = run(&root, recursive(0o002, 0));
    assert_eq!(report.failed, 0, "{:?}", report.first_failure);
    assert_eq!(mode(&deepest), 0o646);
}

#[test]
fn what_lies_below_the_depth_limit_is_a_failure_and_stays() {
    let (_dir, root, deepest) = chain(MAX_DEPTH);
    let report = run(&root, recursive(0o002, 0));
    assert_eq!(report.failed, 1);
    let (path, error) = report.first_failure.unwrap();
    assert_eq!(Some(path.as_path()), deepest.parent());
    assert!(error.get_ref().is_some_and(|e| e.is::<TooDeep>()));
    assert_eq!(mode(&deepest), 0o644);
}

#[test]
fn a_special_bit_asked_for_again_survives_a_group_change() {
    let (_dir, root) = tree();
    let file = root.join("a");
    set_mode(&file, 0o4755);
    let Some(group) = other_group(gid(&file)) else {
        return;
    };
    let change = PermissionChange {
        group: Some(group),
        ..bits(0o4000, 0)
    };
    assert_eq!(run(&file, change).failed, 0);
    assert_eq!((gid(&file), mode(&file)), (group, 0o4755));
}

fn change_of(set: u32, clear: u32) -> ModeChange {
    ModeChange { set, clear }
}

fn written(wanted: u32) -> Plan {
    Plan {
        wanted,
        write_mode: true,
    }
}

fn kept(wanted: u32) -> Plan {
    Plan {
        wanted,
        write_mode: false,
    }
}

#[test]
fn a_change_is_written_unless_it_changes_nothing() {
    use FileType::{Directory, RegularFile};
    let add = change_of(0o020, 0);
    assert_eq!(plan(add, 0o644, RegularFile, false, false), written(0o664));
    let same = change_of(0o004, 0);
    assert_eq!(plan(same, 0o644, RegularFile, false, false), kept(0o644));
    let drop = change_of(0, 0o004);
    assert_eq!(plan(drop, 0o644, Directory, false, false), written(0o640));
}

#[test]
fn a_link_is_never_written() {
    let add = change_of(0o020, 0);
    assert_eq!(
        plan(add, 0o777, FileType::Symlink, false, false),
        kept(0o777)
    );
    assert_eq!(
        plan(add, 0o777, FileType::Symlink, true, false),
        kept(0o777)
    );
    let none = ModeChange::default();
    assert_eq!(
        plan(none, 0o644, FileType::Symlink, true, false),
        kept(0o644)
    );
}

#[test]
fn execute_only_reaches_what_already_runs_and_only_inside_a_recursion() {
    use FileType::{Directory, RegularFile};
    let add_x = change_of(0o111, 0);
    assert_eq!(plan(add_x, 0o644, RegularFile, false, true), kept(0o644));
    assert_eq!(plan(add_x, 0o744, RegularFile, false, true), written(0o755));
    assert_eq!(
        plan(add_x, 0o644, RegularFile, false, false),
        written(0o755)
    );
    assert_eq!(plan(add_x, 0o644, Directory, false, true), written(0o755));
}

#[test]
fn a_new_group_rewrites_the_mode_only_when_a_mode_was_asked_for() {
    use FileType::RegularFile;
    let same = change_of(0o004, 0);
    assert_eq!(plan(same, 0o644, RegularFile, true, false), written(0o644));
    let none = ModeChange::default();
    assert_eq!(plan(none, 0o644, RegularFile, true, false), kept(0o644));
}

#[test]
fn old_set_id_bits_go_with_a_new_group_on_files_only_and_asked_ones_stay() {
    use FileType::{Directory, RegularFile};
    let drop_w = change_of(0, 0o002);
    assert_eq!(
        plan(drop_w, 0o6757, RegularFile, true, false),
        written(0o755)
    );
    assert_eq!(
        plan(drop_w, 0o6757, RegularFile, false, false),
        written(0o6755)
    );
    assert_eq!(
        plan(drop_w, 0o2757, Directory, true, false),
        written(0o2755)
    );
    let asked = change_of(0o2000, 0);
    assert_eq!(
        plan(asked, 0o755, RegularFile, true, false),
        written(0o2755)
    );
}
