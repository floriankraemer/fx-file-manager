use super::book::{RECENT_SERVERS_MAX, ServerBook};
use super::fixtures::{sid, ssh};
use fx_core::RemotePath;

fn folder(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

fn book_of(ids: &[&str]) -> ServerBook {
    let mut book = ServerBook::default();
    for id in ids {
        book.upsert(ssh(id));
    }
    book
}

#[test]
fn a_book_survives_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fx").join("servers.toml");
    let mut book = book_of(&["alpha", "beta"]);
    book.remember(&sid("beta"), &folder("/srv"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    book.save_to(&path).unwrap();
    assert_eq!(ServerBook::load_from(&path), book);
}

#[test]
fn a_missing_file_gives_an_empty_book() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        ServerBook::load_from(&dir.path().join("none.toml")),
        ServerBook::default()
    );
}

#[test]
fn a_corrupt_file_is_moved_aside_and_gives_an_empty_book() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("servers.toml");
    std::fs::write(&path, "[[server]\nbroken").unwrap();
    assert_eq!(ServerBook::load_from(&path), ServerBook::default());
    assert!(dir.path().join("servers.toml.corrupt").exists());
    assert!(!path.exists());
}

#[test]
fn upsert_replaces_a_profile_with_the_same_id() {
    let mut book = book_of(&["alpha"]);
    let mut renamed = ssh("alpha");
    renamed.name = "Renamed".to_owned();
    book.upsert(renamed);
    assert_eq!(book.servers.len(), 1);
    assert_eq!(book.profile(&sid("alpha")).unwrap().name, "Renamed");
}

#[test]
fn removing_a_server_drops_its_recents_and_reports_a_missing_one() {
    let mut book = book_of(&["alpha", "beta"]);
    book.remember(&sid("alpha"), &folder("/a"));
    assert!(book.remove(&sid("alpha")).is_some());
    assert!(book.recent.is_empty());
    assert!(book.remove(&sid("alpha")).is_none());
}

#[test]
fn remembering_puts_the_server_first_with_a_visit_time() {
    let mut book = book_of(&["alpha", "beta"]);
    assert!(book.remember(&sid("alpha"), &folder("/a")));
    assert!(book.remember(&sid("beta"), &folder("/b")));
    assert_eq!(book.recent[0].server, sid("beta"));
    assert!(book.recent[0].opened > 0);
    assert_eq!(book.last_folder(&sid("alpha")), Some(&folder("/a")));
}

#[test]
fn remembering_the_same_folder_again_only_stamps_the_time() {
    let mut book = book_of(&["alpha"]);
    book.remember(&sid("alpha"), &folder("/a"));
    book.recent[0].opened = 1;
    assert!(!book.remember(&sid("alpha"), &folder("/a")));
    assert!(book.recent[0].opened > 1);
    assert_eq!(book.recent.len(), 1);
}

#[test]
fn another_folder_of_the_same_server_replaces_its_recent() {
    let mut book = book_of(&["alpha"]);
    book.remember(&sid("alpha"), &folder("/a"));
    assert!(book.remember(&sid("alpha"), &folder("/b")));
    assert_eq!(book.recent.len(), 1);
    assert_eq!(book.last_folder(&sid("alpha")), Some(&folder("/b")));
}

#[test]
fn only_the_five_latest_servers_stay_recent() {
    let ids: Vec<String> = (0..RECENT_SERVERS_MAX + 2)
        .map(|i| format!("s{i}"))
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut book = book_of(&refs);
    for id in &refs {
        book.remember(&sid(id), &folder("/"));
    }
    assert_eq!(book.recent.len(), RECENT_SERVERS_MAX);
    assert_eq!(book.recent[0].server, sid(refs[refs.len() - 1]));
    assert!(book.last_folder(&sid("s0")).is_none());
}

#[test]
fn forgetting_a_recent_says_whether_it_existed() {
    let mut book = book_of(&["alpha"]);
    book.remember(&sid("alpha"), &folder("/"));
    assert!(book.forget_recent(&sid("alpha")));
    assert!(!book.forget_recent(&sid("alpha")));
}

#[test]
fn servers_move_to_a_new_position_and_bad_moves_change_nothing() {
    let mut book = book_of(&["a", "b", "c"]);
    assert!(book.move_server(0, 2));
    let ids: Vec<_> = book.servers.iter().map(|p| p.id.to_string()).collect();
    assert_eq!(ids, ["b", "c", "a"]);
    assert!(!book.move_server(1, 1));
    assert!(!book.move_server(3, 0));
    assert!(!book.move_server(0, 3));
}

#[test]
fn ids_are_slugs_numbered_on_a_clash() {
    let mut book = ServerBook::default();
    assert_eq!(book.unique_id("My Server!").as_str(), "my-server");
    book.upsert(ssh("my-server"));
    assert_eq!(book.unique_id("My Server").as_str(), "my-server-2");
    assert_eq!(book.unique_id("***").as_str(), "server");
    assert_eq!(book.unique_id("").as_str(), "server");
}
