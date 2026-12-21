//! The Connect dialog against the rig: saving, testing, signing in and reordering servers.

use super::*;
use crate::servers::{ConnectRow, ConnectTarget, DraftError, FormDraft, FormKind, SignInResult};
use fx_remote::{ServerConfig, ServerDraft};

/// An anonymous FTP form, so nothing goes to the keychain.
fn ftp_draft(rig: &Rig) -> FormDraft {
    let mut draft = FormDraft::new(FormKind::Ftp);
    draft.host = "127.0.0.1".to_owned();
    draft.port = "1".to_owned();
    draft.name = "Files".to_owned();
    draft.anonymous = true;
    draft.starting_folder = rig.remote("").path.as_str().to_owned();
    draft
}

fn drive_draft() -> FormDraft {
    let mut draft = FormDraft::new(FormKind::GoogleDrive);
    draft.client_id = "client".to_owned();
    draft.client_secret = "secret".to_owned();
    draft
}

#[test]
fn an_edited_draft_keeps_its_id_and_a_new_one_gets_a_free_one() {
    let rig = rig(Caps::LOCAL);
    let mut draft = ftp_draft(&rig);
    draft.name = "srv".to_owned();
    assert_eq!(rig.ex.draft_profile(&draft).unwrap().id, sid("srv-2"));
    draft.editing = Some(sid("srv"));
    assert_eq!(rig.ex.draft_profile(&draft).unwrap().id, sid("srv"));
}

#[test]
fn an_invalid_draft_is_neither_saved_nor_tested() {
    let mut rig = rig(Caps::LOCAL);
    let draft = FormDraft::new(FormKind::Ssh);
    assert_eq!(rig.ex.test_draft(&draft), Err(DraftError::MissingHost));
    assert_eq!(rig.ex.save_draft(&draft), Err(DraftError::MissingHost));
    assert_eq!(
        rig.ex.save_and_open_draft(&draft),
        Err(DraftError::MissingHost)
    );
    assert_eq!(rig.ex.servers().len(), 1);
}

#[test]
fn a_connection_test_reports_why_the_server_cannot_be_reached() {
    let mut rig = rig(Caps::LOCAL);
    let draft = ftp_draft(&rig);
    let token = rig.ex.test_draft(&draft).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let result = loop {
        assert!(Instant::now() < deadline, "the test did not finish");
        rig.ex.poll();
        if let Some(result) = rig.ex.take_test_result(token) {
            break result;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(result.is_err());
    assert_eq!(rig.ex.servers().len(), 1, "testing does not save");
}

#[test]
fn saving_and_opening_a_draft_lists_the_new_server_in_the_tab() {
    let mut rig = rig(Caps::LOCAL);
    let draft = ftp_draft(&rig);
    rig.ex.save_and_open_draft(&draft).unwrap();
    settle(&mut rig.ex);
    assert_eq!(rig.ex.servers().len(), 2);
    assert!(rig.ex.active().location().is_remote());
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
}

#[test]
fn a_finished_sign_in_saves_the_account_and_opens_it() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex
        .finish_drive_sign_in(&drive_draft(), &sid("gd"), "me@example.com")
        .unwrap();
    let profile = rig.ex.server(&sid("gd")).unwrap();
    assert_eq!(profile.name, "me@example.com");
    assert!(matches!(
        &profile.config,
        ServerConfig::GoogleDrive { account_email, .. } if account_email == "me@example.com"
    ));
    assert!(rig.ex.active().location().is_remote());
}

#[test]
fn signing_in_with_a_draft_of_another_kind_fails_without_a_browser() {
    let mut rig = rig(Caps::LOCAL);
    let draft = ftp_draft(&rig);
    let started = rig.ex.start_drive_sign_in(&draft).unwrap();
    assert_eq!(started.server, sid("files"));
    let deadline = Instant::now() + Duration::from_secs(10);
    let result: SignInResult = loop {
        assert!(Instant::now() < deadline, "sign-in did not finish");
        if let Some(result) = rig.ex.take_drive_sign_in(started.token) {
            break result;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(result, Err(crate::t("connect.drive.not_drive").to_owned()));
    assert!(rig.ex.take_drive_sign_in(started.token).is_none());
}

#[test]
fn removing_a_saved_google_account_forgets_it_at_once() {
    let mut rig = rig(Caps::LOCAL);
    let mut draft = drive_draft();
    draft.name = "Drive".to_owned();
    let profile = draft.to_profile(sid("fx-test-drive")).unwrap();
    rig.ex.remotes.book.upsert(profile);
    rig.ex.remove_saved_server(&sid("fx-test-drive"));
    assert!(rig.ex.server(&sid("fx-test-drive")).is_none());
    rig.ex.remove_saved_server(&sid("srv"));
    assert!(rig.ex.servers().is_empty());
    rig.ex.remove_server_and_sign_out(&sid("ghost"));
}

#[test]
fn a_connect_row_names_the_kind_of_connection_it_leads_to() {
    let rig = rig(Caps::LOCAL);
    let row = |target| ConnectRow {
        kind: ConnectRowKind::Saved,
        title: String::new(),
        detail: String::new(),
        target,
    };
    let saved = row(ConnectTarget::Server(sid("srv")));
    assert_eq!(rig.ex.connect_row_kind(&saved), Some(FormKind::Ssh));
    let gone = row(ConnectTarget::Server(sid("ghost")));
    assert_eq!(rig.ex.connect_row_kind(&gone), None);
    let typed = row(ConnectTarget::Draft(ServerDraft {
        name: "typed".to_owned(),
        config: drive_draft().to_config().unwrap(),
        starting_folder: rig.remote("").path,
    }));
    assert_eq!(rig.ex.connect_row_kind(&typed), Some(FormKind::GoogleDrive));
    let share = row(ConnectTarget::NetworkShare("//nas/share".to_owned()));
    assert_eq!(rig.ex.connect_row_kind(&share), None);
}

#[test]
fn moving_servers_and_forgetting_recents_is_written_to_disk() {
    let mut rig = rig(Caps::LOCAL);
    let path = rig.dir.path().join("servers.toml");
    rig.ex.remotes.book_path = Some(path.clone());
    rig.ex.remotes.book.upsert(ssh("two"));
    assert_eq!(rig.ex.server_last_used(&sid("srv")), None);
    rig.open();
    assert!(rig.ex.server_last_used(&sid("srv")).is_some());
    rig.ex.move_server(0, 1);
    rig.ex.forget_recent_server(&sid("srv"));
    let saved = crate::servers::ServerBook::load_from(&path);
    let ids: Vec<_> = saved.servers.iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids, [sid("two"), sid("srv")]);
    assert!(saved.recent.is_empty());
    assert_eq!(rig.ex.server_last_used(&sid("srv")), None);
}

#[test]
fn files_on_a_server_cannot_be_opened() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let row = super::super::tests::row_of(&rig.ex, "a.txt");
    rig.ex.activate(row);
    assert!(has_error(&mut rig.ex, crate::t("notice.remote_open")));
    rig.ex.open_with(row);
    assert!(has_error(&mut rig.ex, crate::t("notice.remote_open")));
    assert!(rig.ex.can_rename(1));
    assert!(!rig.ex.can_rename(2), "bulk rename is local only");
}

#[test]
fn a_server_tab_is_neither_revalidated_nor_polled() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let generation = rig.ex.active().generation();
    rig.ex.revalidate();
    assert_eq!(rig.ex.active().generation(), generation);
    assert!(!rig.ex.needs_idle_tick());
}
