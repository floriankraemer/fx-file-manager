//! What operations on a server refuse to do, and how the transfers they start are labelled.

use super::*;
use crate::undo::{Direction, ReplayRun};

fn read_only() -> Caps {
    Caps {
        writable: false,
        ..Caps::LOCAL
    }
}

#[test]
fn a_read_only_server_refuses_delete_and_rename() {
    let mut rig = rig(read_only());
    rig.open();
    rig.ex.delete_remote(vec![rig.remote_path("a.txt")]);
    assert!(has_error(&mut rig.ex, crate::t("notice.server_read_only")));
    rig.ex.rename_remote(rig.remote_path("a.txt"), "b.txt");
    assert!(has_error(&mut rig.ex, crate::t("notice.server_read_only")));
    assert!(rig.dir.path().join("a.txt").exists());
}

#[test]
fn a_server_without_rename_or_an_impossible_name_is_refused() {
    let mut without = rig(Caps {
        rename: false,
        ..Caps::LOCAL
    });
    without.open();
    without
        .ex
        .rename_remote(without.remote_path("a.txt"), "b.txt");
    assert!(has_error(
        &mut without.ex,
        crate::t("notice.server_unsupported")
    ));

    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.rename_remote(rig.remote_path("a.txt"), "..");
    assert!(has_error(&mut rig.ex, crate::t("notice.rename_impossible")));
    rig.ex.create_folder_remote("..");
    assert!(has_error(&mut rig.ex, crate::t("notice.rename_impossible")));
}

#[test]
fn server_operations_ignore_local_paths() {
    let mut rig = rig(Caps::LOCAL);
    let local = rig.dir.path().join("a.txt");
    rig.ex.delete_remote(vec![local.clone()]);
    rig.ex.delete_remote(Vec::new());
    rig.ex.rename_remote(local.clone(), "b.txt");
    rig.ex.create_folder_remote("new");
    settle(&mut rig.ex);
    assert!(local.exists());
    assert!(!rig.dir.path().join("new").exists());
    assert!(notices(&mut rig.ex).is_empty());
}

#[test]
fn a_move_from_a_disconnected_server_is_refused() {
    let mut rig = rig(Caps::LOCAL);
    let source = rig.remote_path("a.txt");
    let dest = rig.dir.path().join("sub");
    rig.ex.transfer_remote(vec![source.clone()], &dest, false);
    rig.ex.transfer_remote(vec![source], &dest, true);
    assert!(has_error(&mut rig.ex, crate::t("error.not_connected")));
    assert!(rig.dir.path().join("a.txt").exists());
}

#[test]
fn a_replay_that_cannot_run_ends_the_multi_step_run_with_the_reason() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.history.run = Some(ReplayRun {
        direction: Direction::Redo,
        remaining: 1,
    });
    assert!(rig.ex.replay_fs(&sid("srv"), Direction::Redo).is_none());
    let text = rig.ex.undo_failure().unwrap().to_owned();
    assert!(text.contains(crate::t("error.not_connected")), "{text}");
    assert!(has_error(&mut rig.ex, &text));
}

#[test]
fn transfer_labels_name_the_server_on_either_side() {
    let rig = rig(Caps::LOCAL);
    let local = rig.dir.path().join("sub");
    let remote = rig.remote_path("a.txt");
    let from_server = rig
        .ex
        .remote_label(std::slice::from_ref(&remote), &local, true);
    assert!(from_server.contains("srv"), "{from_server}");
    let local_only = rig
        .ex
        .remote_label(std::slice::from_ref(&local), &local, false);
    assert!(local_only.contains("sub"), "{local_only}");
    assert_eq!(rig.ex.server_folder_name(&local), "sub");
    assert_eq!(rig.ex.server_folder_name(&remote), "srv · a.txt");
}
