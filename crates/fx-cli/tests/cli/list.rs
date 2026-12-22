//! Listing, walking and searching through the real `fx` binary.

use crate::support::{fails, fx, ok, run, tree};
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn list_shows_kind_size_and_utc_mtime() {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path());
    let file = std::fs::File::options()
        .write(true)
        .open(dir.path().join("a.txt"))
        .unwrap();
    // 2024-01-01 01:01:00 UTC
    file.set_modified(UNIX_EPOCH + Duration::from_secs(1_704_070_860))
        .unwrap();
    drop(file);

    let (stdout, stderr) = ok(fx().arg(dir.path()));

    let row = format!("- {:>12} 2024-01-01 01:01 a.txt", 5);
    assert!(stdout.lines().any(|l| l == row), "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with("d ") && l.ends_with(" sub"))
    );
    assert!(stderr.starts_with("2 entries · "), "{stderr}");
    assert!(stderr.contains("storage: "), "{stderr}");
}

#[test]
fn list_options_change_what_is_printed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("only"), "").unwrap();

    let (stdout, stderr) = ok(fx().arg(dir.path()).args([
        "--names",
        "--no-sort",
        "--backend",
        "std",
        "--storage",
        "hdd",
    ]));
    assert_eq!(stdout, "- only\n");
    assert!(stderr.starts_with("1 entry · "), "{stderr}");

    for storage in ["ssd", "network", "removable"] {
        let (stdout, _) = ok(fx().arg(dir.path()).args(["--quiet", "--storage", storage]));
        assert!(stdout.is_empty(), "{stdout}");
    }
}

#[cfg(unix)]
#[test]
fn list_marks_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("nowhere", dir.path().join("link")).unwrap();
    let (stdout, _) = ok(fx().arg(dir.path()).arg("--names"));
    assert_eq!(stdout, "l link\n");
}

#[test]
fn a_missing_directory_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    for cmd in [
        fx().arg(&missing),
        fx().arg("walk").arg(&missing),
        fx().arg("find").arg(&missing).arg("x"),
    ] {
        let stderr = fails(cmd);
        assert!(
            stderr.starts_with("fx: ") && stderr.contains("missing"),
            "{stderr}"
        );
    }
}

#[test]
fn walk_counts_and_optionally_prints_every_path() {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path());
    let root = dir.path();

    let (stdout, stderr) = ok(fx()
        .arg("walk")
        .arg(root)
        .args(["--print", "--backend", "std"]));
    let mut lines: Vec<&str> = stdout.lines().collect();
    lines.sort_unstable();
    let mut expected = [
        root.join("a.txt"),
        root.join("sub"),
        root.join("sub").join("b.txt"),
    ]
    .map(|p| p.display().to_string());
    expected.sort_unstable();
    assert_eq!(lines, expected);
    assert!(
        stderr.starts_with("2 files, 1 dir, 0 symlinks · "),
        "{stderr}"
    );

    let (stdout, _) = ok(fx().arg("walk").arg(root).args(["--print", "--quiet"]));
    assert!(stdout.is_empty(), "{stdout}");
}

#[test]
fn find_matches_names_ignoring_case_unless_asked() {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path());

    let (stdout, stderr) = ok(fx().arg("find").arg(dir.path()).arg("B.TXT"));
    let expected = dir.path().join("sub").join("b.txt");
    assert_eq!(stdout, format!("{}\n", expected.display()));
    assert!(
        stderr.starts_with("1 match · 2 dirs scanned · first result "),
        "{stderr}"
    );

    let (stdout, stderr) = ok(fx().arg("find").arg(dir.path()).args([
        "B.TXT",
        "--case-sensitive",
        "--backend",
        "std",
        "--storage",
        "ssd",
    ]));
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.starts_with("0 matches · 2 dirs scanned · no match · "),
        "{stderr}"
    );
}

#[test]
fn find_relative_globs_match_across_folders() {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path());
    let find = |extra: &[&str]| {
        ok(fx()
            .arg("find")
            .arg(dir.path())
            .arg("sub*b.txt")
            .args(extra))
    };

    assert!(find(&[]).0.is_empty());
    assert!(find(&["--relative"]).0.trim_end().ends_with("b.txt"));
    let (stdout, stderr) = find(&["--relative", "--quiet"]);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.starts_with("1 match · "), "{stderr}");
}

#[cfg(unix)]
#[test]
fn find_reports_unreadable_folders() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&locked).is_ok() {
        return; // root ignores permissions
    }

    let (_, stderr) = ok(fx().arg("find").arg(dir.path()).arg("x"));
    let (_, quiet) = ok(fx().arg("find").arg(dir.path()).args(["x", "--quiet"]));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();

    let line = format!("unreadable: {}: ", locked.display());
    assert!(
        stderr.contains(&line) && stderr.contains(", 1 unreadable"),
        "{stderr}"
    );
    assert!(!quiet.contains(&line), "{quiet}");
}

#[test]
fn a_reader_that_went_away_fails_without_a_message() {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path());
    for args in [&[][..], &["walk", "--print"][..], &["find"][..]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut cmd = fx();
        match args {
            [] => cmd.arg(dir.path()),
            ["find"] => cmd.arg("find").arg(dir.path()).arg("txt"),
            _ => cmd.args(args).arg(dir.path()),
        };
        let (out, _, stderr) = run(cmd.stdout(writer));
        assert!(!out.status.success(), "{args:?}: {stderr}");
        assert!(!stderr.contains("fx:"), "{args:?}: {stderr}");
    }
}
