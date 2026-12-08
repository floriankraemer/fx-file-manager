use super::Explorer;
use super::tests::{row_of, settle};
use crate::ops::{Notice, NoticeKind};
use fx_core::Resolution;
use std::fs;
use std::path::{Path, PathBuf};

fn explorer_in(root: &Path) -> Explorer {
    let mut explorer = Explorer::new(root.to_path_buf(), || {});
    settle(&mut explorer);
    explorer
}

fn last_notice(explorer: &mut Explorer) -> Notice {
    let mut last = None;
    while let Some(notice) = explorer.take_notice() {
        last = Some(notice);
    }
    last.expect("expected a notice")
}

fn undo(explorer: &mut Explorer) -> Notice {
    explorer.undo();
    settle(explorer);
    last_notice(explorer)
}

fn redo(explorer: &mut Explorer) -> Notice {
    explorer.redo();
    settle(explorer);
    last_notice(explorer)
}

fn folder_with(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in names {
        fs::write(root.join(name), name).unwrap();
    }
    (dir, root)
}

fn move_into(explorer: &mut Explorer, name: &str, dest: &Path) {
    explorer.copy_to_clipboard(&[row_of(explorer, name)], true);
    explorer.paste(Some(dest.to_path_buf()));
}

fn answer_keep_both(explorer: &mut Explorer) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        explorer.poll();
        let waiting = explorer
            .transfers()
            .into_iter()
            .find_map(|t| t.conflict.map(|c| (t.id, c.id)));
        if let Some((transfer, conflict)) = waiting {
            return explorer.answer_conflict(transfer, conflict, Resolution::KeepBoth, false);
        }
        assert!(std::time::Instant::now() < deadline, "no conflict arrived");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn a_rename_is_undone_and_redone() {
    let (_dir, root) = folder_with(&["a.txt"]);
    let mut explorer = explorer_in(&root);
    assert!(!explorer.can_undo() && !explorer.can_redo());
    explorer.rename(row_of(&explorer, "a.txt"), "b.txt");
    settle(&mut explorer);
    assert_eq!(
        explorer.undo_label().as_deref(),
        Some("Rename a.txt to b.txt")
    );

    let notice = undo(&mut explorer);
    assert_eq!(notice.text, "Undid: Rename a.txt to b.txt");
    assert!(root.join("a.txt").exists() && !root.join("b.txt").exists());
    assert!(!explorer.can_undo() && explorer.can_redo());
    assert_eq!(
        explorer.redo_label().as_deref(),
        Some("Rename a.txt to b.txt")
    );

    assert_eq!(redo(&mut explorer).text, "Redid: Rename a.txt to b.txt");
    assert!(root.join("b.txt").exists() && !root.join("a.txt").exists());
    assert!(explorer.can_undo() && !explorer.can_redo());
}

#[test]
fn a_bulk_rename_is_undone_as_a_whole() {
    let (_dir, root) = folder_with(&["a", "b"]);
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(vec![
        (root.join("a"), root.join("b")),
        (root.join("b"), root.join("a")),
    ]);
    settle(&mut explorer);
    assert_eq!(fs::read(root.join("a")).unwrap(), b"b");

    assert_eq!(undo(&mut explorer).text, "Undid: Rename 2 items");
    assert_eq!(fs::read(root.join("a")).unwrap(), b"a");
    redo(&mut explorer);
    assert_eq!(fs::read(root.join("a")).unwrap(), b"b");
}

#[test]
fn a_created_folder_is_removed_and_created_again() {
    let (_dir, root) = folder_with(&[]);
    let mut explorer = explorer_in(&root);
    explorer.create_folder("New");
    settle(&mut explorer);
    assert!(root.join("New").is_dir());

    assert_eq!(undo(&mut explorer).text, "Undid: Create folder New");
    assert!(!root.join("New").exists());
    assert_eq!(redo(&mut explorer).text, "Redid: Create folder New");
    assert!(root.join("New").is_dir());
}

#[test]
fn a_folder_that_got_content_is_kept_and_the_entry_dropped() {
    let (_dir, root) = folder_with(&[]);
    let mut explorer = explorer_in(&root);
    explorer.create_folder("New");
    settle(&mut explorer);
    fs::write(root.join("New/f"), b"x").unwrap();

    let notice = undo(&mut explorer);
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(
        notice.text.starts_with("Could not undo Create folder New"),
        "{}",
        notice.text
    );
    assert!(root.join("New/f").exists());
    assert!(!explorer.can_undo() && !explorer.can_redo());
}

#[test]
fn a_move_goes_back_and_forth_under_its_conflict_name() {
    let (_dir, root) = folder_with(&["a.txt"]);
    fs::create_dir(root.join("dst")).unwrap();
    fs::write(root.join("dst/a.txt"), b"other").unwrap();
    let mut explorer = explorer_in(&root);
    move_into(&mut explorer, "a.txt", &root.join("dst"));
    answer_keep_both(&mut explorer);
    settle(&mut explorer);
    assert_eq!(fs::read(root.join("dst/a (2).txt")).unwrap(), b"a.txt");

    assert_eq!(undo(&mut explorer).text, "Undid: Move a.txt");
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"a.txt");
    assert_eq!(fs::read(root.join("dst/a.txt")).unwrap(), b"other");
    assert!(!root.join("dst/a (2).txt").exists());

    redo(&mut explorer);
    assert!(root.join("dst/a (2).txt").exists() && !root.join("a.txt").exists());
}

#[test]
fn undoing_a_move_never_overwrites_what_took_its_place() {
    let (_dir, root) = folder_with(&["a.txt"]);
    fs::create_dir(root.join("dst")).unwrap();
    let mut explorer = explorer_in(&root);
    move_into(&mut explorer, "a.txt", &root.join("dst"));
    settle(&mut explorer);
    fs::write(root.join("a.txt"), b"new").unwrap();

    let notice = undo(&mut explorer);
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(notice.text.contains("a.txt"), "{}", notice.text);
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"new");
    assert!(root.join("dst/a.txt").exists());
    assert!(!explorer.can_undo() && !explorer.can_redo());
}

#[test]
fn a_partly_failed_move_undoes_what_it_can() {
    let (_dir, root) = folder_with(&["a", "b"]);
    fs::create_dir(root.join("dst")).unwrap();
    let mut explorer = explorer_in(&root);
    explorer.copy_to_clipboard(&[row_of(&explorer, "a"), row_of(&explorer, "b")], true);
    explorer.paste(Some(root.join("dst")));
    settle(&mut explorer);
    fs::remove_file(root.join("dst/a")).unwrap();

    let notice = undo(&mut explorer);
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(notice.text.starts_with("Undid 1 of 2"), "{}", notice.text);
    assert!(root.join("b").exists() && !root.join("a").exists());
    assert_eq!(explorer.redo_label().as_deref(), Some("Move b"));
}

#[test]
fn a_copy_is_recorded_for_undo() {
    let (_dir, root) = folder_with(&["a.txt"]);
    fs::create_dir(root.join("dst")).unwrap();
    let mut explorer = explorer_in(&root);
    explorer.copy_to_clipboard(&[row_of(&explorer, "a.txt")], false);
    explorer.paste(Some(root.join("dst")));
    settle(&mut explorer);
    assert_eq!(explorer.undo_label().as_deref(), Some("Copy a.txt"));
}

/// Uses the real OS trash, so it leaves the file in the user's trash on purpose.
#[test]
#[ignore = "writes into the real OS trash; run with --ignored"]
fn trashing_a_file_can_be_undone_and_redone_through_the_real_trash() {
    let (_dir, root) = folder_with(&["bin.txt"]);
    let mut explorer = explorer_in(&root);

    explorer.delete(&[row_of(&explorer, "bin.txt")], false);
    settle(&mut explorer);
    assert!(!root.join("bin.txt").exists());
    assert_eq!(
        explorer.undo_label().as_deref(),
        Some("Move bin.txt to trash")
    );

    assert_eq!(undo(&mut explorer).text, "Undid: Move bin.txt to trash");
    assert_eq!(fs::read(root.join("bin.txt")).unwrap(), b"bin.txt");

    assert_eq!(redo(&mut explorer).text, "Redid: Move bin.txt to trash");
    assert!(!root.join("bin.txt").exists());
}

#[test]
fn a_new_operation_clears_redo_and_a_delete_records_nothing() {
    let (_dir, root) = folder_with(&["a", "b"]);
    let mut explorer = explorer_in(&root);
    explorer.rename(row_of(&explorer, "a"), "c");
    settle(&mut explorer);
    undo(&mut explorer);
    assert!(explorer.can_redo());

    explorer.delete(&[row_of(&explorer, "b")], true);
    settle(&mut explorer);
    assert!(explorer.can_redo() && !explorer.can_undo());

    explorer.create_folder("New");
    settle(&mut explorer);
    assert!(!explorer.can_redo() && explorer.can_undo());
}

#[test]
fn undo_and_redo_are_refused_while_busy_and_say_so_when_empty() {
    let (_dir, root) = folder_with(&["a.txt"]);
    fs::create_dir(root.join("dst")).unwrap();
    let mut explorer = explorer_in(&root);
    assert_eq!(undo(&mut explorer).text, "Nothing to undo");
    assert_eq!(redo(&mut explorer).text, "Nothing to redo");

    explorer.rename(row_of(&explorer, "a.txt"), "b.txt");
    settle(&mut explorer);
    explorer.copy_to_clipboard(&[row_of(&explorer, "b.txt")], false);
    explorer.paste(Some(root.join("dst")));
    assert!(explorer.busy());
    explorer.undo();
    assert_eq!(last_notice(&mut explorer).text, crate::t("notice.busy"));
    settle(&mut explorer);
    assert!(root.join("b.txt").exists(), "nothing was undone");
}

fn chain_of_renames(explorer: &mut Explorer, names: &[&str]) {
    for pair in names.windows(2) {
        explorer.rename(row_of(explorer, pair[0]), pair[1]);
        settle(explorer);
    }
}

fn exists(root: &Path, names: &[&str]) -> Vec<bool> {
    names.iter().map(|n| root.join(n).exists()).collect()
}

#[test]
fn the_history_lists_both_stacks_newest_first() {
    let (_dir, root) = folder_with(&["a.txt"]);
    let mut explorer = explorer_in(&root);
    chain_of_renames(&mut explorer, &["a.txt", "b.txt", "c.txt"]);
    let view = explorer.undo_history();
    assert!(view.redo.is_empty());
    let recorded = view.undo[0].at;
    assert_eq!(view.undo[0].label, "Rename b.txt to c.txt");
    assert_eq!(view.undo[1].label, "Rename a.txt to b.txt");
    explorer.undo();
    settle(&mut explorer);
    let view = explorer.undo_history();
    assert_eq!(view.redo[0].label, "Rename b.txt to c.txt");
    assert_eq!(view.undo.len(), 1);
    assert_eq!(view.redo[0].at, recorded);
}

#[test]
fn undo_to_takes_back_every_entry_down_to_the_row_one_job_at_a_time() {
    let (_dir, root) = folder_with(&["a.txt"]);
    let mut explorer = explorer_in(&root);
    chain_of_renames(&mut explorer, &["a.txt", "b.txt", "c.txt", "d.txt"]);
    explorer.undo_to(1);
    settle(&mut explorer);
    assert_eq!(
        exists(&root, &["a.txt", "b.txt", "c.txt", "d.txt"]),
        [false, true, false, false]
    );
    assert_eq!(explorer.undo_history().undo.len(), 1);
    assert_eq!(explorer.undo_history().redo.len(), 2);
    assert_eq!(
        last_notice(&mut explorer).text,
        "Undid: Rename b.txt to c.txt"
    );
    assert_eq!(explorer.undo_failure(), None);
}

#[test]
fn redo_to_does_again_every_entry_up_to_the_row() {
    let (_dir, root) = folder_with(&["a.txt"]);
    let mut explorer = explorer_in(&root);
    chain_of_renames(&mut explorer, &["a.txt", "b.txt", "c.txt", "d.txt"]);
    explorer.undo_to(2);
    settle(&mut explorer);
    assert!(root.join("a.txt").exists());
    explorer.redo_to(1);
    settle(&mut explorer);
    assert_eq!(
        exists(&root, &["a.txt", "b.txt", "c.txt", "d.txt"]),
        [false, false, true, false]
    );
    assert_eq!(explorer.undo_history().redo.len(), 1);
}

#[test]
fn a_run_stops_at_the_first_failure_and_names_it() {
    let (_dir, root) = folder_with(&["a.txt"]);
    let mut explorer = explorer_in(&root);
    chain_of_renames(&mut explorer, &["a.txt", "b.txt", "c.txt"]);
    fs::write(root.join("b.txt"), "in the way").unwrap();
    explorer.undo_to(1);
    settle(&mut explorer);
    assert!(root.join("c.txt").exists() && root.join("b.txt").exists());
    assert!(
        explorer
            .undo_failure()
            .is_some_and(|reason| reason.contains("b.txt"))
    );
    let view = explorer.undo_history();
    assert_eq!((view.undo.len(), view.redo.len()), (1, 0));
}

#[test]
fn a_run_is_refused_while_busy_and_out_of_range_rows_do_nothing() {
    let (_dir, root) = folder_with(&["a.txt"]);
    fs::create_dir(root.join("dst")).unwrap();
    let mut explorer = explorer_in(&root);
    chain_of_renames(&mut explorer, &["a.txt", "b.txt"]);
    while explorer.take_notice().is_some() {}
    explorer.undo_to(7);
    explorer.redo_to(0);
    assert!(explorer.take_notice().is_none());
    explorer.copy_to_clipboard(&[row_of(&explorer, "b.txt")], false);
    explorer.paste(Some(root.join("dst")));
    assert!(explorer.busy());
    explorer.undo_to(0);
    assert_eq!(last_notice(&mut explorer).text, crate::t("notice.busy"));
    settle(&mut explorer);
    assert!(root.join("b.txt").exists() && explorer.can_undo());
}
