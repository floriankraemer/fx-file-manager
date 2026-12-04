use super::fixtures::{sid, ssh, ssh_config};
use super::ssh_config::parse_ssh_config_hosts;
use super::{ConnectRowKind, ConnectTarget, ServerBook, connect_rows};
use fx_core::RemotePath;

fn kinds(rows: &[super::ConnectRow]) -> Vec<ConnectRowKind> {
    rows.iter().map(|r| r.kind).collect()
}

fn hosts(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

fn sample_book() -> ServerBook {
    let mut book = ServerBook::default();
    book.upsert(ssh("alpha"));
    book.upsert(ssh("beta"));
    book.remember(&sid("beta"), &RemotePath::new("/srv").unwrap());
    book
}

#[test]
fn an_empty_query_lists_recents_then_saved_then_ssh_hosts() {
    let rows = connect_rows("", &sample_book(), &hosts(&["prod"]));
    assert_eq!(
        kinds(&rows),
        [
            ConnectRowKind::Recent,
            ConnectRowKind::Saved,
            ConnectRowKind::SshHost
        ]
    );
    assert_eq!(rows[0].target, ConnectTarget::Server(sid("beta")));
    assert_eq!(rows[0].detail, "sftp://beta/srv");
    assert_eq!(rows[1].target, ConnectTarget::Server(sid("alpha")));
}

#[test]
fn a_query_filters_case_insensitively_by_name_or_id() {
    let rows = connect_rows("ALP", &sample_book(), &hosts(&["prod", "alpine"]));
    let titles: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["alpha", "alpine"]);
}

#[test]
fn ssh_hosts_of_a_saved_server_are_not_offered_twice() {
    let mut book = ServerBook::default();
    book.upsert(super::fixtures::profile("p", ssh_config("prod")));
    let rows = connect_rows("", &book, &hosts(&["prod", "dev"]));
    let ssh_titles: Vec<_> = rows
        .iter()
        .filter(|r| r.kind == ConnectRowKind::SshHost)
        .map(|r| r.title.as_str())
        .collect();
    assert_eq!(ssh_titles, ["dev"]);
}

#[test]
fn user_at_host_comes_first_as_a_direct_row() {
    let rows = connect_rows("alex@studio.example", &sample_book(), &[]);
    assert_eq!(rows[0].kind, ConnectRowKind::Direct);
    assert!(matches!(rows[0].target, ConnectTarget::Draft(_)));
}

#[test]
fn a_pasted_url_comes_first_as_a_url_row() {
    let rows = connect_rows("sftp://alex@studio.example/srv", &sample_book(), &[]);
    assert_eq!(rows[0].kind, ConnectRowKind::Url);
    assert_eq!(rows[0].detail, "sftp://alex@studio.example/srv");
    assert!(matches!(rows[0].target, ConnectTarget::Draft(_)));
}

#[test]
fn a_query_without_match_gives_no_rows() {
    assert!(connect_rows("zzz", &sample_book(), &hosts(&["prod"])).is_empty());
}

#[test]
fn ssh_config_hosts_skip_patterns_negations_and_repeats() {
    let text = "Host prod staging # comment\n  HostName x\nhost = dev\nHost *\nHost !secret web-?\nHost prod\nHostName nothost\n";
    assert_eq!(parse_ssh_config_hosts(text), ["prod", "staging", "dev"]);
}

#[test]
fn ssh_config_without_hosts_gives_none() {
    assert!(parse_ssh_config_hosts("").is_empty());
}
