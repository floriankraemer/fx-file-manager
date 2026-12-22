//! `fx cp` and `fx mv` through the real binary.

use crate::support::{fails, fx, ok};
use std::fs;
use std::path::Path;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// `src` holding "new" and an already existing `out/src` holding "old".
fn conflict(root: &Path) {
    fs::write(root.join("src"), "new").unwrap();
    fs::create_dir(root.join("out")).unwrap();
    fs::write(root.join("out").join("src"), "old").unwrap();
}

#[test]
fn copy_to_a_new_name_and_several_sources_into_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a"), "A").unwrap();
    fs::write(root.join("b"), "B").unwrap();
    fs::create_dir(root.join("out")).unwrap();

    ok(fx().arg("cp").arg(root.join("a")).arg(root.join("copy")));
    assert_eq!(read(&root.join("copy")), "A");

    let (_, stderr) = ok(fx()
        .arg("cp")
        .args([root.join("a"), root.join("b"), root.join("out")]));
    assert_eq!(read(&root.join("out").join("a")), "A");
    assert_eq!(read(&root.join("out").join("b")), "B");
    assert!(stderr.starts_with("2 files, 2 B"), "{stderr}");

    let stderr = fails(
        fx().arg("cp")
            .args([root.join("a"), root.join("b"), root.join("none")]),
    );
    assert!(stderr.contains("not a directory"), "{stderr}");
}

#[test]
fn each_conflict_policy_is_honoured() {
    for (policy, kept) in [("skip", "old"), ("overwrite", "new"), ("keep-both", "old")] {
        let dir = tempfile::tempdir().unwrap();
        conflict(dir.path());
        let out = dir.path().join("out");
        let (_, stderr) = ok(fx()
            .arg("cp")
            .arg(dir.path().join("src"))
            .arg(&out)
            .args(["--conflict", policy]));
        assert_eq!(read(&out.join("src")), kept, "{policy}");
        let entries = fs::read_dir(&out).unwrap().count();
        assert_eq!(
            entries,
            if policy == "keep-both" { 2 } else { 1 },
            "{policy}"
        );
        assert_eq!(stderr.contains("1 skipped"), policy == "skip", "{stderr}");
    }
}

#[test]
fn newer_and_identical_policies_leave_an_up_to_date_target() {
    let dir = tempfile::tempdir().unwrap();
    conflict(dir.path());
    let (src, out) = (dir.path().join("src"), dir.path().join("out"));
    let cp = |policy: &str| {
        ok(fx()
            .arg("cp")
            .arg(&src)
            .arg(&out)
            .args(["--conflict", policy]))
    };
    let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let file = fs::File::options().write(true).open(&src).unwrap();
    file.set_modified(past).unwrap();
    drop(file);

    cp("overwrite-if-newer");
    assert_eq!(read(&out.join("src")), "old");

    fs::write(out.join("src"), "new").unwrap();
    let target = fs::File::options()
        .write(true)
        .open(out.join("src"))
        .unwrap();
    target.set_modified(past).unwrap();
    drop(target);
    let (_, stderr) = cp("skip-identical");
    assert!(stderr.contains("1 skipped"), "{stderr}");
}

#[test]
fn planner_overrides_reach_the_engine() {
    for schedule in ["streaming", "two-phase", "two-phase-inode"] {
        let dir = tempfile::tempdir().unwrap();
        let dst = dir.path().join("copy");
        fs::write(dir.path().join("src"), "data").unwrap();
        let (_, stderr) = ok(fx()
            .arg("cp")
            .arg(dir.path().join("src"))
            .arg(&dst)
            .args(["--workers", "2", "--method", "read-write", "--verify"])
            .args(["--storage", "ssd", "--quiet", "--schedule", schedule]));
        assert_eq!(read(&dst), "data");
        let name = schedule.trim_end_matches("-inode");
        let plan = format!("2 workers, {name}, read-write");
        assert!(stderr.contains(&plan), "{stderr}");
    }
}

#[test]
fn unknown_methods_are_refused() {
    for (flag, name) in [("--method", "rename"), ("--experimental", "read-write")] {
        let stderr = fails(fx().args(["cp", "a", "b", flag, name]));
        assert!(stderr.contains("unknown"), "{stderr}");
    }
}

#[test]
fn an_unavailable_experiment_warns_and_still_copies() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("src"), "data").unwrap();
    let dst = dir.path().join("copy");
    let (_, stderr) = ok(fx()
        .arg("cp")
        .arg(dir.path().join("src"))
        .arg(&dst)
        .args(["--experimental", "uring"]));
    assert_eq!(read(&dst), "data");
    let warned = stderr.contains("no io_uring support");
    assert_eq!(warned, !cfg!(feature = "uring"), "{stderr}");
}

#[test]
fn move_within_a_volume_renames() {
    let dir = tempfile::tempdir().unwrap();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::write(&src, "data").unwrap();
    let (_, stderr) = ok(fx().arg("mv").arg(&src).arg(&dst));
    assert!(!src.exists());
    assert_eq!(read(&dst), "data");
    assert!(stderr.trim_end().ends_with("rename"), "{stderr}");
}

#[test]
fn a_failed_item_is_reported_and_fails_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let stderr = fails(
        fx().arg("cp")
            .arg(dir.path().join("missing"))
            .arg(dir.path().join("dst")),
    );
    assert!(stderr.contains("missing"), "{stderr}");
    assert!(stderr.contains("errors"), "{stderr}");
}

#[test]
fn local_only_commands_refuse_server_urls() {
    for args in [
        ["cp", "sftp://box/a", "b"],
        ["mv", "a", "sftp://box/b"],
        ["find", "sftp://box/a", "x"],
    ] {
        let stderr = fails(fx().args(args));
        assert!(
            stderr.contains("does not support server locations"),
            "{stderr}"
        );
    }
}
