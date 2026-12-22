mod connect;
mod refusals;
mod undo;

use super::ServerFollowUp;
use super::tests::{settle, with_state_in};
use super::*;
use crate::explorer::servers::remote_tab_title;
use crate::ops::{Notice, NoticeKind};
use crate::remote_paths::{child_of, entry_path, is_remote_path, location_of, path_of, remote_of};
use crate::servers::fixtures::{FakeDialer, FakeFs, remote_at, sid, ssh};
use crate::servers::{ConnectRowKind, ConnectionManager, ConnectionState, ServerAction};
use crate::settings::{ReopenFolder, TabTitle};
use crate::state::WindowState;
use crate::tab::LoadState;
use fx_core::{Caps, FsError, LocalFs, Location, RemoteLocation};
use fx_remote::Secrets;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::time::Duration;

struct Rig {
    ex: Explorer,
    fs: Arc<FakeFs>,
    dialer: Arc<FakeDialer>,
    dir: tempfile::TempDir,
}

fn rig(caps: Caps) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "hello").unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let mut ex = Explorer::new(dir.path().to_path_buf(), || {});
    settle(&mut ex);
    let fs = FakeFs::new(caps);
    let dialer = FakeDialer::new(Arc::clone(&fs));
    ex.remotes.connections = ConnectionManager::new(Arc::clone(&dialer) as _);
    ex.remotes.book.upsert(ssh("srv"));
    Rig {
        ex,
        fs,
        dialer,
        dir,
    }
}

impl Rig {
    fn remote(&self, relative: &str) -> RemoteLocation {
        let base = LocalFs::remote_path(self.dir.path()).unwrap();
        let path = if relative.is_empty() {
            base
        } else {
            base.child(relative).unwrap()
        };
        RemoteLocation {
            kind: fx_core::ProviderKind::Sftp,
            server: sid("srv"),
            path,
        }
    }

    fn remote_path(&self, relative: &str) -> PathBuf {
        path_of(&Location::Remote(self.remote(relative)))
    }

    fn open(&mut self) {
        self.ex.navigate(Location::Remote(self.remote("")));
        settle(&mut self.ex);
    }

    fn state(&self) -> ConnectionState {
        self.ex.connection_state(&sid("srv"))
    }

    fn lose(&mut self, reason: &str) {
        let (_, attempt) = self
            .ex
            .remotes
            .connections
            .live_attempt(&sid("srv"))
            .unwrap();
        assert!(
            self.ex
                .remotes
                .connections
                .mark_lost(&sid("srv"), attempt, reason)
        );
    }
}

fn wait_until(ex: &mut Explorer, what: &str, done: impl Fn(&Explorer) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(ex) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        ex.poll();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn notices(ex: &mut Explorer) -> Vec<Notice> {
    std::iter::from_fn(|| ex.take_notice()).collect()
}

fn has_error(ex: &mut Explorer, text: &str) -> bool {
    notices(ex)
        .iter()
        .any(|n| n.kind == NoticeKind::Error && n.text == text)
}

fn failure(ex: &Explorer) -> Option<String> {
    match ex.active().state() {
        LoadState::Failed(text) => Some(text.clone()),
        _ => None,
    }
}

fn listed_names(ex: &Explorer) -> Vec<String> {
    let LoadState::Loaded(view) = ex.active().state() else {
        panic!("not loaded: {:?}", ex.active().state());
    };
    view.listing
        .entries
        .iter()
        .map(|e| view.listing.name(e).to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_server_tab_connects_and_lists_through_the_dialer() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    assert_eq!(rig.state(), ConnectionState::Live);
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
    assert_eq!(rig.ex.active_caps(), Caps::LOCAL);
    assert_eq!(rig.dialer.dial_count(), 1);
}

#[test]
fn a_successful_visit_is_remembered_as_the_servers_last_folder() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    assert_eq!(
        rig.ex.remotes.book.last_folder(&sid("srv")),
        Some(&rig.remote("").path)
    );
    assert_eq!(rig.ex.recent_servers().len(), 1);
}

#[test]
fn a_failed_first_connection_fails_the_waiting_tab_with_the_reason() {
    let mut rig = rig(Caps::LOCAL);
    *rig.dialer.failure.lock().unwrap() = Some("bad password".to_owned());
    rig.open();
    let LoadState::Failed(text) = rig.ex.active().state() else {
        panic!("expected a failure");
    };
    assert!(text.contains("bad password"), "{text}");
    assert!(matches!(rig.state(), ConnectionState::Lost(_)));
}

#[test]
fn an_unknown_server_fails_the_tab_without_dialing() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.navigate(Location::Remote(remote_at("ghost", "/")));
    settle(&mut rig.ex);
    assert_eq!(
        failure(&rig.ex),
        Some(crate::t("error.unknown_server").to_owned())
    );
    assert_eq!(rig.dialer.dial_count(), 0);
}

#[test]
fn refreshing_a_disconnected_tab_keeps_its_listing_and_never_dials() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.disconnect_server(&sid("srv"));
    rig.ex.refresh();
    settle(&mut rig.ex);
    assert_eq!(rig.dialer.dial_count(), 1);
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
    assert_eq!(rig.ex.active_caps(), Caps::NONE);
}

#[test]
fn a_lost_connection_keeps_the_stale_listing_and_refuses_changes() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.lose("boom");
    assert_eq!(rig.ex.active_caps(), Caps::NONE);
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
    let banner = rig.ex.connection_banner(rig.ex.active()).unwrap();
    assert_eq!(banner.message, "Connection to srv lost.");
    assert!(banner.note.contains("boom"));
    let status = rig.ex.remote_status(rig.ex.active()).unwrap();
    assert!(
        status.starts_with("SFTP · connection lost · listing from"),
        "{status}"
    );
    rig.ex.create_folder("new");
    assert!(has_error(&mut rig.ex, crate::t("error.not_connected")));
    assert!(!rig.dir.path().join("new").exists());
}

#[test]
fn a_listing_that_hits_a_dropped_connection_marks_the_server_lost() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.fs.fail_listing(FsError::Connection("reset".to_owned()));
    rig.ex.refresh();
    wait_until(&mut rig.ex, "the lost state", |ex| {
        matches!(ex.connection_state(&sid("srv")), ConnectionState::Lost(_))
    });
    assert!(rig.ex.connection_banner(rig.ex.active()).is_some());
}

#[test]
fn refreshing_into_a_dropped_connection_keeps_the_stale_listing() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.fs.fail_listing(FsError::Connection("reset".to_owned()));
    rig.ex.refresh();
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
    wait_until(&mut rig.ex, "the lost state", |ex| {
        matches!(ex.connection_state(&sid("srv")), ConnectionState::Lost(_))
    });
    assert_eq!(failure(&rig.ex), None);
    assert!(listed_names(&rig.ex).contains(&"a.txt".to_owned()));
    assert_eq!(rig.ex.active_caps(), Caps::NONE);
}

#[test]
fn navigating_to_a_lost_server_dials_again() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.lose("boom");
    rig.ex.navigate(Location::Remote(rig.remote("sub")));
    settle(&mut rig.ex);
    assert_eq!(rig.dialer.dial_count(), 2);
    assert_eq!(rig.state(), ConnectionState::Live);
}

#[test]
fn a_restored_server_tab_stays_disconnected() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = crate::servers::ServerBook::default();
    book.upsert(ssh("srv"));
    book.save_to(&dir.path().join("servers.toml")).unwrap();
    let remote = Location::Remote(remote_at("srv", "/data"));
    let state = State {
        windows: vec![WindowState {
            tabs: vec![remote],
            active_tab: 0,
            groups: Vec::new(),
            size: None,
        }],
        ..State::default()
    };
    let ex = with_state_in(dir.path(), None, dir.path(), Settings::default(), state);
    assert_eq!(
        ex.connection_state(&sid("srv")),
        ConnectionState::Disconnected
    );
    assert!(ex.active().location().is_remote());
    assert_eq!(
        failure(&ex),
        Some(crate::t("error.not_connected").to_owned())
    );
}

#[test]
fn server_tabs_are_not_restored_when_the_setting_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.servers.restore_remote_tabs = false;
    let state = State {
        windows: vec![WindowState {
            tabs: vec![
                Location::Local(dir.path().to_path_buf()),
                Location::Remote(remote_at("srv", "/data")),
            ],
            active_tab: 0,
            groups: Vec::new(),
            size: None,
        }],
        ..State::default()
    };
    let ex = with_state_in(dir.path(), None, dir.path(), settings, state);
    assert_eq!(ex.windows[0].tabs.len(), 1);
    assert!(!ex.active().location().is_remote());
}

#[test]
fn tab_titles_follow_the_setting() {
    use TabTitle::*;
    assert_eq!(remote_tab_title(Server, "NAS", Some("docs")), "NAS");
    assert_eq!(remote_tab_title(Folder, "NAS", Some("docs")), "docs");
    assert_eq!(remote_tab_title(Folder, "NAS", None), "NAS");
    assert_eq!(remote_tab_title(ServerFolder, "NAS", None), "NAS");
    let both = remote_tab_title(ServerFolder, "NAS", Some("docs"));
    assert!(both.contains("NAS") && both.contains("docs"), "{both}");
}

#[test]
fn the_tab_title_names_the_server_by_its_profile() {
    let mut rig = rig(Caps::LOCAL);
    let mut renamed = ssh("srv");
    renamed.name = "Studio".to_owned();
    rig.ex.remotes.book.upsert(renamed);
    rig.ex.settings.servers.tab_title = TabTitle::Server;
    rig.ex.navigate(Location::Remote(rig.remote("sub")));
    settle(&mut rig.ex);
    assert_eq!(rig.ex.tab_title(rig.ex.active()), "Studio");
}

#[test]
fn remote_paths_round_trip_through_their_url_form() {
    let location = Location::Remote(remote_at("srv", "/dir/my file"));
    let path = path_of(&location);
    assert!(is_remote_path(&path));
    assert_eq!(location_of(&path), location);
    assert_eq!(remote_of(&path).unwrap().path.as_str(), "/dir/my file");
    assert!(remote_of(Path::new("/home/me")).is_none());
    assert!(remote_of(Path::new("bogus://x/y")).is_none());
}

#[test]
fn entry_paths_name_the_entry_exactly_even_with_odd_characters() {
    let folder = path_of(&Location::Remote(remote_at("srv", "/dir")));
    for name in ["plain", "with space", "100%", "a\\b", "ünï"] {
        let entry = entry_path(&folder, OsStr::new(name));
        let remote = remote_of(&entry).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(remote.path.file_name(), Some(name), "{name}");
    }
}

#[test]
fn a_name_that_leaves_the_folder_is_no_child() {
    let folder = Location::Remote(remote_at("srv", "/dir"));
    for name in ["..", ".", "", "a/b"] {
        assert!(child_of(&folder, OsStr::new(name)).is_none(), "{name:?}");
    }
    let local = Location::Local(PathBuf::from("/x"));
    assert_eq!(
        child_of(&local, OsStr::new("y")),
        Some(Location::Local(PathBuf::from("/x/y")))
    );
}

#[test]
fn only_drags_that_cross_servers_are_forced_to_copy() {
    let remote = |id: &str| path_of(&Location::Remote(remote_at(id, "/d/f")));
    let local = PathBuf::from("/tmp/f");
    let dest_of = |id: &str| path_of(&Location::Remote(remote_at(id, "/d")));
    assert!(!Explorer::crosses_servers(
        std::slice::from_ref(&local),
        Path::new("/tmp/d")
    ));
    assert!(Explorer::crosses_servers(
        std::slice::from_ref(&local),
        &dest_of("a")
    ));
    assert!(Explorer::crosses_servers(
        &[remote("a")],
        Path::new("/tmp/d")
    ));
    assert!(!Explorer::crosses_servers(&[remote("a")], &dest_of("a")));
    assert!(Explorer::crosses_servers(&[remote("a")], &dest_of("b")));
    assert!(Explorer::crosses_servers(
        &[remote("a"), local],
        &dest_of("a")
    ));
}

#[test]
fn dragging_a_local_file_onto_a_server_copies_it() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let dest = rig.remote_path("sub");
    rig.ex
        .drop_into(vec![rig.dir.path().join("a.txt")], &dest, false);
    settle(&mut rig.ex);
    assert!(rig.dir.path().join("a.txt").exists());
    assert_eq!(
        fs::read(rig.dir.path().join("sub/a.txt")).unwrap(),
        b"hello"
    );
}

#[test]
fn a_move_inside_one_server_moves() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let (from, dest) = (rig.remote_path("a.txt"), rig.remote_path("sub"));
    rig.ex.drop_into(vec![from], &dest, false);
    settle(&mut rig.ex);
    assert!(!rig.dir.path().join("a.txt").exists());
    assert!(rig.dir.path().join("sub/a.txt").exists());
}

#[test]
fn a_read_only_server_refuses_a_drop() {
    let caps = Caps {
        writable: false,
        ..Caps::LOCAL
    };
    let mut rig = rig(caps);
    rig.open();
    let dest = rig.remote_path("sub");
    rig.ex
        .drop_into(vec![rig.dir.path().join("a.txt")], &dest, true);
    settle(&mut rig.ex);
    assert!(!rig.dir.path().join("sub/a.txt").exists());
    assert!(has_error(&mut rig.ex, crate::t("notice.server_read_only")));
}

#[test]
fn deleting_on_a_server_without_trash_is_permanent_and_asks_first() {
    let mut rig = rig(Caps {
        trash: false,
        ..Caps::LOCAL
    });
    rig.open();
    let paths = vec![rig.remote_path("a.txt")];
    let prompt = rig.ex.remote_delete_prompt(&paths).unwrap();
    assert!(prompt.permanent);
    assert!(rig.ex.must_delete_permanently(&paths));
}

#[test]
fn deleting_on_a_server_with_a_trash_is_recoverable() {
    let mut rig = rig(Caps {
        trash: true,
        ..Caps::LOCAL
    });
    rig.open();
    let paths = vec![rig.remote_path("a.txt")];
    assert!(!rig.ex.remote_delete_prompt(&paths).unwrap().permanent);
    assert!(!rig.ex.must_delete_permanently(&paths));
}

#[test]
fn there_is_no_delete_prompt_for_read_only_disconnected_or_local_paths() {
    let mut read_only = rig(Caps {
        writable: false,
        ..Caps::LOCAL
    });
    read_only.open();
    let remote = vec![read_only.remote_path("a.txt")];
    assert!(read_only.ex.remote_delete_prompt(&remote).is_none());
    assert!(
        read_only
            .ex
            .remote_delete_prompt(&[read_only.dir.path().join("a.txt")])
            .is_none()
    );
    assert!(read_only.ex.remote_delete_prompt(&[]).is_none());
    let idle = rig(Caps::LOCAL);
    let remote = vec![idle.remote_path("a.txt")];
    assert!(idle.ex.remote_delete_prompt(&remote).is_none());
    assert!(idle.ex.must_delete_permanently(&remote));
    assert!(
        !idle
            .ex
            .must_delete_permanently(&[idle.dir.path().join("a.txt")])
    );
}

#[test]
fn a_file_can_be_replaced_on_a_server_only_with_rename() {
    let mut with = rig(Caps::LOCAL);
    with.open();
    assert!(with.ex.can_replace_at(&with.remote_path("a.txt")));
    let mut without = rig(Caps {
        rename: false,
        ..Caps::LOCAL
    });
    without.open();
    assert!(!without.ex.can_replace_at(&without.remote_path("a.txt")));
    assert!(without.ex.can_replace_at(Path::new("/tmp/x")));
    let idle = rig(Caps::LOCAL);
    assert!(!idle.ex.can_replace_at(&idle.remote_path("a.txt")));
}

#[test]
fn bookmarks_search_thumbnails_and_archives_are_refused_on_server_tabs() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let before = rig.ex.bookmarks().len();
    rig.ex.add_bookmark(rig.remote_path("sub"));
    assert_eq!(rig.ex.bookmarks().len(), before);
    assert!(has_error(&mut rig.ex, crate::t("notice.bookmark_remote")));
    rig.ex.request_search("a");
    assert!(!notices(&mut rig.ex).is_empty());
    rig.ex.settings.thumbnails = true;
    assert!(rig.ex.thumb_key(0, 64).is_none());
    rig.ex.extract_here(&[0]);
    assert!(has_error(&mut rig.ex, crate::t("error.remote_archive")));
}

#[test]
fn saving_an_unchanged_profile_keeps_the_connection() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.save_server(ssh("srv"), Secrets::default());
    settle(&mut rig.ex);
    assert_eq!(rig.dialer.dial_count(), 1);
}

#[test]
fn saving_a_changed_profile_reconnects_a_live_or_lost_server_but_not_an_idle_one() {
    let mut changed = ssh("srv");
    changed.name = "Renamed".to_owned();

    let mut live = rig(Caps::LOCAL);
    live.open();
    live.ex.save_server(changed.clone(), Secrets::default());
    wait_until(&mut live.ex, "the second dial", |ex| {
        ex.remotes.connections.live(&sid("srv")).is_some() && live.dialer.dial_count() == 2
    });

    let mut lost = rig(Caps::LOCAL);
    lost.open();
    lost.lose("boom");
    lost.ex.save_server(changed.clone(), Secrets::default());
    wait_until(&mut lost.ex, "the redial", |_| {
        lost.dialer.dial_count() == 2
    });

    let mut idle = rig(Caps::LOCAL);
    idle.ex.save_server(changed, Secrets::default());
    settle(&mut idle.ex);
    assert_eq!(idle.dialer.dial_count(), 0);
    assert_eq!(idle.ex.server(&sid("srv")).unwrap().name, "Renamed");
}

#[test]
fn removing_a_server_forgets_it_and_leaves_its_tabs_with_their_listing() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.remove_server(&sid("srv"));
    assert!(rig.ex.server(&sid("srv")).is_none());
    assert!(rig.ex.recent_servers().is_empty());
    assert_eq!(rig.state(), ConnectionState::Disconnected);
    assert!(matches!(rig.ex.active().state(), LoadState::Loaded(_)));
}

#[test]
fn an_unsaved_server_is_listed_while_connected_and_leaves_when_disconnected() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.add_session_server(ssh("tmp"), Secrets::default());
    assert_eq!(rig.ex.server_entries().len(), 1);
    rig.ex.connect_server(&sid("tmp"));
    wait_until(&mut rig.ex, "the session server", |ex| {
        ex.connection_state(&sid("tmp")) == ConnectionState::Live
    });
    let entries = rig.ex.server_entries();
    assert_eq!(entries.len(), 2);
    assert!(entries[0].saved && !entries[1].saved);
    assert!(!rig.ex.is_saved_server(&sid("tmp")));
    rig.ex.disconnect_server(&sid("tmp"));
    assert!(rig.ex.server(&sid("tmp")).is_none());
    assert_eq!(rig.ex.server_entries().len(), 1);
}

#[test]
fn opening_a_server_starts_where_the_setting_says() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    let last = Location::Remote(rig.remote(""));
    assert_eq!(rig.ex.server_location(&sid("srv")), Some(last));
    rig.ex.settings.servers.reopen = ReopenFolder::StartingFolder;
    let Some(Location::Remote(start)) = rig.ex.server_location(&sid("srv")) else {
        panic!();
    };
    assert!(start.path.is_root());
    assert!(rig.ex.server_location(&sid("ghost")).is_none());
}

#[test]
fn opening_a_server_in_a_new_tab_adds_a_tab_on_it() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.open_server(&sid("srv"), true);
    settle(&mut rig.ex);
    assert_eq!(rig.ex.windows[0].tabs.len(), 2);
    assert!(rig.ex.active().location().is_remote());
}

#[test]
fn disconnecting_asks_when_another_tab_shares_the_connection() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    assert!(
        rig.ex
            .run_server_action(&sid("srv"), ServerAction::Disconnect)
            .is_none()
    );
    assert_eq!(rig.state(), ConnectionState::Disconnected);
    rig.open();
    rig.ex.new_tab(Location::Remote(rig.remote("sub")));
    settle(&mut rig.ex);
    let follow = rig
        .ex
        .run_server_action(&sid("srv"), ServerAction::Disconnect);
    let Some(ServerFollowUp::ConfirmDisconnect(id, impact)) = follow else {
        panic!("expected a confirmation");
    };
    assert_eq!((id, impact.tabs), (sid("srv"), 2));
    assert_eq!(rig.state(), ConnectionState::Live);
}

#[test]
fn server_actions_that_need_a_dialog_are_handed_back() {
    let mut rig = rig(Caps::LOCAL);
    assert!(matches!(
        rig.ex.run_server_action(&sid("srv"), ServerAction::Edit),
        Some(ServerFollowUp::Edit(_))
    ));
    assert!(matches!(
        rig.ex
            .run_server_action(&sid("srv"), ServerAction::OpenInOtherPane),
        Some(ServerFollowUp::OtherPane(_))
    ));
}

#[test]
fn the_server_menu_offers_edit_only_for_saved_servers() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.add_session_server(ssh("tmp"), Secrets::default());
    let has_edit = |ex: &Explorer, id: &str| {
        ex.server_menu(&sid(id), false).iter().any(|e| {
            matches!(
                e,
                crate::servers::ServerMenuEntry::Item {
                    action: ServerAction::Edit,
                    ..
                }
            )
        })
    };
    assert!(has_edit(&rig.ex, "srv"));
    assert!(!has_edit(&rig.ex, "tmp"));
    assert!(rig.ex.server_menu(&sid("ghost"), true).is_empty());
}

#[test]
fn closing_the_server_tabs_leaves_a_windows_last_tab_on_a_local_folder() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.new_tab(Location::Remote(rig.remote("sub")));
    settle(&mut rig.ex);
    rig.ex.close_server_tabs(&sid("srv"));
    assert_eq!(rig.ex.windows[0].tabs.len(), 1);
    assert!(!rig.ex.active().location().is_remote());
}

#[test]
fn the_machine_chip_and_breadcrumbs_describe_a_server_tab() {
    let mut rig = rig(Caps::LOCAL);
    assert!(rig.ex.machine_chip(rig.ex.active()).is_none());
    assert!(rig.ex.tab_breadcrumbs(rig.ex.active()).is_empty());
    assert!(rig.ex.remote_status(rig.ex.active()).is_none());
    rig.ex.navigate(Location::Remote(rig.remote("sub")));
    settle(&mut rig.ex);
    let chip = rig.ex.machine_chip(rig.ex.active()).unwrap();
    assert_eq!((chip.name.as_str(), chip.saved), ("srv", true));
    assert_eq!(chip.liveness, crate::servers::Liveness::Live);
    assert_eq!(
        rig.ex
            .tab_breadcrumbs(rig.ex.active())
            .last()
            .unwrap()
            .label,
        "sub"
    );
    assert_eq!(rig.ex.provider_name(&sid("srv")), Some("SFTP"));
    assert!(rig.ex.provider_name(&sid("ghost")).is_none());
}

#[test]
fn cancelling_a_server_navigation_returns_to_the_previous_folder() {
    let mut rig = rig(Caps::LOCAL);
    rig.open();
    rig.ex.cancel_remote_navigation();
    assert!(!rig.ex.active().location().is_remote());
}

#[test]
fn the_connect_dialog_hides_ssh_config_hosts_when_the_setting_is_off() {
    let mut rig = rig(Caps::LOCAL);
    rig.ex.settings.servers.show_ssh_config_hosts = false;
    let rows = rig.ex.connect_rows("");
    assert!(rows.iter().all(|r| r.kind != ConnectRowKind::SshHost));
    assert_eq!(rows.len(), 1);
}

#[test]
fn the_free_space_of_a_drive_is_hidden_and_forgotten_with_the_setting() {
    let mut rig = rig(Caps::LOCAL);
    let drive = rig.dir.path().to_path_buf();
    rig.ex.space.store(
        drive.clone(),
        Some(fx_core::SpaceInfo {
            total: 100,
            free: 40,
        }),
    );
    rig.ex.settings.show_free_space = true;
    rig.ex.settings.show_free_space_bar = true;
    assert_eq!(rig.ex.free_space(&drive).map(|s| s.free), Some(40));
    rig.ex.settings.show_free_space = false;
    rig.ex.settings.show_free_space_bar = false;
    assert!(rig.ex.free_space(&drive).is_none());
    rig.ex.apply_free_space_setting(true);
    assert!(rig.ex.space.get(&drive).is_none());
}

#[test]
fn nothing_is_probed_while_the_setting_is_off() {
    let mut rig = rig(Caps::LOCAL);
    let drive = rig.dir.path().to_path_buf();
    rig.ex.settings.show_free_space = false;
    rig.ex.settings.show_free_space_bar = false;
    rig.ex.space.set_drives(vec![drive.clone()]);
    rig.ex.refresh_free_space();
    std::thread::sleep(Duration::from_millis(100));
    rig.ex.poll();
    assert!(rig.ex.space.get(&drive).is_none());
}

#[test]
fn a_location_helper_keeps_local_paths_local() {
    assert_eq!(
        location_of(Path::new("/tmp/x")),
        Location::Local(PathBuf::from("/tmp/x"))
    );
}
