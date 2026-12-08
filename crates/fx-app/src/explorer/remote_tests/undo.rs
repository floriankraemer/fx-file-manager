//! Undo and redo of operations on a server, against the in-memory server of the rig.

use super::*;
use crate::undo::Direction;

fn undo(rig: &mut Rig) -> Vec<Notice> {
    rig.ex.undo();
    settle(&mut rig.ex);
    notices(&mut rig.ex)
}

fn redo(rig: &mut Rig) -> Vec<Notice> {
    rig.ex.redo();
    settle(&mut rig.ex);
    notices(&mut rig.ex)
}

fn exists(rig: &Rig, relative: &str) -> bool {
    rig.dir.path().join(relative).exists()
}

fn failed(notices: &[Notice]) -> bool {
    notices.iter().any(|n| n.kind == NoticeKind::Error)
}

fn rename(rig: &mut Rig, from: &str, to: &str) {
    rig.ex.rename_path(rig.remote_path(from), to);
    settle(&mut rig.ex);
    notices(&mut rig.ex);
}

fn move_into_sub(rig: &mut Rig, names: &[&str]) {
    let sources = names.iter().map(|name| rig.remote_path(name)).collect();
    let dest = rig.remote_path("sub");
    rig.ex.drop_into(sources, &dest, false);
    settle(&mut rig.ex);
    notices(&mut rig.ex);
}

#[test]
fn a_rename_on_a_server_is_undone_and_redone_on_it() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rename(&mut rig, "a.txt", "b.txt");
    assert!(exists(&rig, "b.txt") && !exists(&rig, "a.txt"));
    assert_eq!(
        rig.ex.undo_label().unwrap(),
        crate::tr("undo.rename", &[("from", "a.txt"), ("to", "b.txt")])
    );
    assert!(!failed(&undo(&mut rig)));
    assert!(exists(&rig, "a.txt") && !exists(&rig, "b.txt"));
    assert!(!failed(&redo(&mut rig)));
    assert!(exists(&rig, "b.txt") && !exists(&rig, "a.txt"));
}

#[test]
fn an_undo_never_replaces_an_entry_that_took_the_old_name() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rename(&mut rig, "a.txt", "b.txt");
    fs::write(rig.dir.path().join("a.txt"), "newcomer").unwrap();
    assert!(failed(&undo(&mut rig)));
    assert_eq!(fs::read(rig.dir.path().join("a.txt")).unwrap(), b"newcomer");
    assert_eq!(fs::read(rig.dir.path().join("b.txt")).unwrap(), b"hello");
    assert!(!rig.ex.can_undo() && !rig.ex.can_redo());
}

#[test]
fn a_new_folder_on_a_server_is_removed_by_undo_when_empty_and_made_again_by_redo() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.create_folder("fresh");
    settle(&mut rig.ex);
    assert!(rig.dir.path().join("fresh").is_dir());
    assert!(!failed(&undo(&mut rig)));
    assert!(!exists(&rig, "fresh"));
    assert!(!failed(&redo(&mut rig)));
    assert!(rig.dir.path().join("fresh").is_dir());
}

#[test]
fn undoing_a_new_folder_on_a_server_keeps_it_once_it_holds_something() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.create_folder("fresh");
    settle(&mut rig.ex);
    fs::write(rig.dir.path().join("fresh/kept.txt"), "x").unwrap();
    assert!(failed(&undo(&mut rig)));
    assert!(exists(&rig, "fresh/kept.txt"));
}

#[test]
fn a_move_inside_one_server_is_undone_and_redone() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    move_into_sub(&mut rig, &["a.txt"]);
    assert!(exists(&rig, "sub/a.txt"));
    assert!(!failed(&undo(&mut rig)));
    assert!(exists(&rig, "a.txt") && !exists(&rig, "sub/a.txt"));
    assert!(!failed(&redo(&mut rig)));
    assert!(exists(&rig, "sub/a.txt") && !exists(&rig, "a.txt"));
}

#[test]
fn a_partly_undone_move_on_a_server_keeps_only_what_went_back() {
    let mut rig = rig(Caps::LOCAL);
    fs::write(rig.dir.path().join("b.txt"), "b").unwrap();
    rig.open();
    move_into_sub(&mut rig, &["a.txt", "b.txt"]);
    fs::write(rig.dir.path().join("a.txt"), "newcomer").unwrap();
    assert!(failed(&undo(&mut rig)));
    assert!(exists(&rig, "b.txt") && exists(&rig, "sub/a.txt"));
    assert_eq!(
        rig.ex.redo_label().unwrap(),
        crate::tr("undo.move_one", &[("name", "b.txt")])
    );
    assert!(!failed(&redo(&mut rig)));
    assert!(exists(&rig, "sub/b.txt") && !exists(&rig, "b.txt"));
}

#[test]
fn a_lost_connection_refuses_the_replay_and_keeps_the_entry_for_a_retry() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rename(&mut rig, "a.txt", "b.txt");
    rig.lose("boom");
    let shown = undo(&mut rig);
    let reason = crate::t("error.not_connected");
    assert!(
        shown
            .iter()
            .any(|n| n.kind == NoticeKind::Error && n.text.contains(reason))
    );
    assert!(exists(&rig, "b.txt") && rig.ex.can_undo());
    rig.ex.navigate(Location::Remote(rig.remote("")));
    settle(&mut rig.ex);
    assert!(!failed(&undo(&mut rig)));
    assert!(exists(&rig, "a.txt"));
}

#[test]
fn entries_name_the_server_they_belong_to() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rename(&mut rig, "a.txt", "b.txt");
    let entry = rig.ex.history.peek(Direction::Undo).unwrap();
    assert_eq!(entry.server(), Some(sid("srv")));
}

#[test]
fn deletes_and_copies_on_servers_record_nothing() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.delete_paths(vec![rig.remote_path("a.txt")], true);
    settle(&mut rig.ex);
    assert!(!exists(&rig, "a.txt") && !rig.ex.can_undo());
    fs::write(rig.dir.path().join("c.txt"), "c").unwrap();
    let dest = rig.remote_path("sub");
    rig.ex
        .drop_into(vec![rig.remote_path("c.txt")], &dest, true);
    settle(&mut rig.ex);
    assert!(exists(&rig, "sub/c.txt") && !rig.ex.can_undo());
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("up.txt"), "u").unwrap();
    rig.ex
        .drop_into(vec![elsewhere.path().join("up.txt")], &dest, true);
    settle(&mut rig.ex);
    assert!(exists(&rig, "sub/up.txt") && !rig.ex.can_undo());
}

#[test]
fn a_move_the_server_could_not_do_in_one_step_records_nothing() {
    let mut rig = rig(Caps {
        rename: false,
        server_move: false,
        ..Caps::LOCAL
    });
    rig.open();
    move_into_sub(&mut rig, &["a.txt"]);
    assert!(exists(&rig, "sub/a.txt") && !exists(&rig, "a.txt"));
    assert!(!rig.ex.can_undo());
}
