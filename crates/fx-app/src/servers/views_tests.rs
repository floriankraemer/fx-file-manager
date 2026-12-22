use super::fixtures::{profile, remote_at, ssh};
use super::{
    ConnectionState, DisconnectImpact, Liveness, ServerAction, ServerMenuContext, ServerMenuEntry,
    TerminalOs, disconnect_impact, remote_breadcrumbs, server_entries, server_menu,
    terminal_launch,
};
use crate::transfers::{TransferInfo, TransferState};
use fx_core::{ProviderKind, RemotePath, RunState, Snapshot};
use fx_remote::ServerConfig;
use std::sync::Arc;
use std::time::Duration;

fn state_of(live: &'static [&'static str]) -> impl Fn(&fx_core::ServerId) -> ConnectionState {
    move |id| {
        if live.contains(&id.as_str()) {
            ConnectionState::Live
        } else {
            ConnectionState::Disconnected
        }
    }
}

#[test]
fn entries_list_saved_servers_then_connected_session_servers() {
    let saved = [ssh("a"), ssh("b")];
    let session = [ssh("c"), ssh("d")];
    let entries = server_entries(&saved, &session, state_of(&["b", "d"]));
    let seen: Vec<_> = entries
        .iter()
        .map(|e| (e.id.to_string(), e.saved, e.liveness))
        .collect();
    assert_eq!(
        seen,
        [
            ("a".to_owned(), true, Liveness::Idle),
            ("b".to_owned(), true, Liveness::Live),
            ("d".to_owned(), false, Liveness::Live),
        ]
    );
}

#[test]
fn liveness_follows_the_connection_state() {
    assert_eq!(
        Liveness::from(&ConnectionState::Connecting),
        Liveness::Connecting
    );
    assert_eq!(
        Liveness::from(&ConnectionState::Lost("x".to_owned())),
        Liveness::Lost
    );
}

#[test]
fn only_google_drive_expands_into_roots() {
    let drive = profile(
        "g",
        ServerConfig::GoogleDrive {
            account_email: String::new(),
            client_id: "c".to_owned(),
        },
    );
    let entries = server_entries(&[ssh("a"), drive], &[], state_of(&[]));
    assert!(entries[0].roots.is_empty());
    let paths: Vec<_> = entries[1]
        .roots
        .iter()
        .map(|r| r.location.path.to_string())
        .collect();
    assert_eq!(paths, ["/My Drive", "/Shared drives", "/Shared with me"]);
}

fn menu(
    saved: bool,
    kind: ProviderKind,
    liveness: Liveness,
    panes: bool,
    last: bool,
) -> Vec<ServerMenuEntry> {
    server_menu(&ServerMenuContext {
        saved,
        kind,
        liveness,
        has_panes: panes,
        has_last_folder: last,
    })
}

fn actions(entries: &[ServerMenuEntry]) -> Vec<ServerAction> {
    entries
        .iter()
        .filter_map(|e| match e {
            ServerMenuEntry::Item { action, .. } => Some(*action),
            ServerMenuEntry::Separator => None,
        })
        .collect()
}

#[test]
fn the_menu_of_a_saved_sftp_server_has_every_group() {
    let entries = menu(true, ProviderKind::Sftp, Liveness::Live, true, true);
    use ServerAction::*;
    assert_eq!(
        actions(&entries),
        [
            OpenInNewTab,
            OpenInOtherPane,
            OpenStartingFolder,
            OpenLastFolder,
            Edit,
            Test,
            OpenSshTerminal,
            Disconnect,
            Remove
        ]
    );
    assert_eq!(
        entries
            .iter()
            .filter(|e| **e == ServerMenuEntry::Separator)
            .count(),
        2
    );
}

#[test]
fn the_menu_hides_what_does_not_apply() {
    let entries = menu(false, ProviderKind::Ftp, Liveness::Idle, false, false);
    use ServerAction::*;
    assert_eq!(
        actions(&entries),
        [
            OpenInNewTab,
            OpenStartingFolder,
            OpenLastFolder,
            Test,
            Disconnect,
            Remove
        ]
    );
    let enabled = |wanted| {
        entries.iter().any(
            |e| matches!(e, ServerMenuEntry::Item { action, enabled: true } if *action == wanted),
        )
    };
    assert!(!enabled(OpenLastFolder));
    assert!(!enabled(Disconnect));
    assert!(enabled(Remove));
}

#[test]
fn only_remove_is_destructive_and_its_label_depends_on_saving() {
    assert!(ServerAction::Remove.destructive());
    assert!(!ServerAction::Disconnect.destructive());
    assert_ne!(
        ServerAction::Remove.label(true),
        ServerAction::Remove.label(false)
    );
}

#[test]
fn breadcrumbs_list_each_folder_outermost_first_and_none_at_the_root() {
    assert!(remote_breadcrumbs(&remote_at("a", "/")).is_empty());
    let crumbs = remote_breadcrumbs(&remote_at("a", "/srv/app/logs"));
    let labels: Vec<_> = crumbs.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["srv", "app", "logs"]);
    assert_eq!(
        crumbs[1].location.path,
        RemotePath::new("/srv/app").unwrap()
    );
}

fn info(id: u64, state: TransferState, snapshot: Option<Snapshot>) -> TransferInfo {
    TransferInfo {
        id,
        label: format!("t{id}"),
        state,
        snapshot,
        rate: 0.0,
        eta: None,
        conflict: None,
        errors: Arc::new(Vec::new()),
        summary: None,
    }
}

fn snapshot(bytes: (u64, u64), files: (u64, u64), bytes_complete: bool) -> Snapshot {
    Snapshot {
        bytes_done: bytes.0,
        files_done: files.0,
        bytes_total: bytes.1,
        files_total: files.1,
        errors: 0,
        skipped: 0,
        cloned: 0,
        walk_complete: true,
        bytes_complete,
        state: RunState::Running,
        disk_full: false,
        pending_conflicts: 0,
        current: None,
        elapsed: Duration::ZERO,
    }
}

#[test]
fn finished_transfers_do_not_count_and_disconnecting_needs_no_confirmation_alone() {
    let done = info(1, TransferState::Finished, None);
    let impact = disconnect_impact(&[done], 1);
    assert!(impact.transfers.is_empty());
    assert!(!impact.needs_confirm());
    assert!(!impact.stops_transfers());
}

#[test]
fn a_second_tab_or_a_running_transfer_needs_confirmation() {
    assert!(disconnect_impact(&[], 2).needs_confirm());
    let running = info(1, TransferState::Running, None);
    let impact = disconnect_impact(&[running], 1);
    assert!(impact.needs_confirm() && impact.stops_transfers());
}

#[test]
fn transfer_progress_counts_bytes_once_known_and_files_before() {
    let known = info(
        1,
        TransferState::Running,
        Some(snapshot((500, 1000), (1, 4), true)),
    );
    let unknown = info(
        2,
        TransferState::Running,
        Some(snapshot((500, 0), (812, 1240), false)),
    );
    let waiting = info(3, TransferState::Queued, None);
    let impact = disconnect_impact(&[known, unknown, waiting], 0);
    assert!(!impact.transfers[0].in_files);
    assert!((impact.transfers[0].fraction() - 0.5).abs() < 1e-6);
    assert!(impact.transfers[1].in_files);
    assert_eq!(impact.transfers[1].progress_text(), "812 of 1,240 files");
    assert_eq!(impact.transfers[2].fraction(), 0.0);
    assert_eq!(impact.transfers[2].progress_text(), "");
}

#[test]
fn the_summary_names_transfers_and_tabs() {
    let both = DisconnectImpact {
        transfers: disconnect_impact(
            &[
                info(1, TransferState::Running, None),
                info(2, TransferState::Paused, None),
            ],
            3,
        )
        .transfers,
        tabs: 3,
    };
    assert_eq!(
        both.summary(),
        "This connection is used by 2 transfers and 3 tabs."
    );
    let tabs_only = DisconnectImpact {
        transfers: Vec::new(),
        tabs: 1,
    };
    assert_eq!(tabs_only.summary(), "This connection is used by 1 tab.");
}

fn all_available(_: &str) -> bool {
    true
}

fn ssh_argv() -> Vec<String> {
    ["ssh", "host"].map(str::to_owned).to_vec()
}

#[test]
fn linux_uses_the_first_available_terminal_with_its_lead_arguments() {
    let only_konsole = |name: &str| name == "konsole" || name == "xterm";
    assert_eq!(
        terminal_launch(TerminalOs::Linux, &ssh_argv(), &only_konsole).unwrap(),
        ["konsole", "-e", "ssh", "host"]
    );
    assert!(terminal_launch(TerminalOs::Linux, &ssh_argv(), &|_| false).is_none());
    assert_eq!(
        terminal_launch(TerminalOs::Linux, &ssh_argv(), &all_available).unwrap()[0],
        "x-terminal-emulator"
    );
}

#[test]
fn windows_prefers_windows_terminal_and_falls_back_to_cmd() {
    assert_eq!(
        terminal_launch(TerminalOs::Windows, &ssh_argv(), &all_available).unwrap(),
        ["wt.exe", "ssh", "host"]
    );
    assert_eq!(
        terminal_launch(TerminalOs::Windows, &ssh_argv(), &|_| false).unwrap(),
        ["cmd.exe", "/c", "start", "", "ssh", "host"]
    );
}

#[test]
fn macos_quotes_the_command_for_the_terminal_script() {
    let argv = ["ssh", "-t", "it's \"x\""].map(str::to_owned);
    let launch = terminal_launch(TerminalOs::MacOs, &argv, &all_available).unwrap();
    assert_eq!(launch[0], "osascript");
    assert!(
        launch[2].contains(r#"do script "'ssh' '-t' 'it'\\''s \"x\"'""#),
        "{}",
        launch[2]
    );
}

#[test]
fn on_path_finds_a_known_program_and_rejects_nonsense() {
    assert!(!super::on_path("definitely-not-a-program-fx"));
}

#[test]
fn every_server_action_has_its_own_label() {
    use ServerAction::*;
    let actions = [
        OpenInNewTab,
        OpenInOtherPane,
        OpenStartingFolder,
        OpenLastFolder,
        Edit,
        Test,
        OpenSshTerminal,
        Disconnect,
        Remove,
    ];
    let labels: std::collections::BTreeSet<_> =
        actions.map(|a| a.label(true)).into_iter().collect();
    assert_eq!(labels.len(), actions.len());
    assert!(labels.iter().all(|label| !label.starts_with("servers.")));
}

#[test]
fn on_path_sees_the_system_shell_and_the_current_os_matches_the_build() {
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    assert!(super::on_path(shell));
    let os = TerminalOs::current();
    assert_eq!(os == TerminalOs::Windows, cfg!(windows));
    assert_eq!(os == TerminalOs::MacOs, cfg!(target_os = "macos"));
}
