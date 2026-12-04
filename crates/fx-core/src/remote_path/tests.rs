use super::*;

fn p(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

#[test]
fn new_normalizes_dots_and_empty_segments() {
    assert_eq!(p("//a/./b//c/").as_str(), "/a/b/c");
}

#[test]
fn dotdot_pops_a_segment() {
    assert_eq!(p("/a/b/../c").as_str(), "/a/c");
}

#[test]
fn dotdot_above_root_is_refused() {
    assert_eq!(RemotePath::new("/a/../.."), Err(LocationError::EscapesRoot));
}

#[test]
fn empty_and_control_characters_are_refused() {
    assert_eq!(RemotePath::new(""), Err(LocationError::EmptyPath));
    assert_eq!(
        RemotePath::new("a\nb"),
        Err(LocationError::ControlCharacter)
    );
}

#[test]
fn join_ignores_a_leading_slash_and_stays_under_self() {
    assert_eq!(p("/a").join("/b").unwrap().as_str(), "/a/b");
}

#[test]
fn child_refuses_names_that_navigate() {
    let base = p("/a");
    for name in ["", ".", "..", "x/y"] {
        assert_eq!(
            base.child(name),
            Err(LocationError::InvalidName),
            "{name:?}"
        );
    }
}

#[test]
fn child_keeps_a_backslash_name() {
    assert_eq!(p("/a").child("b\\c").unwrap().file_name(), Some("b\\c"));
}

#[test]
fn root_has_no_parent_or_file_name() {
    let root = RemotePath::root();
    assert!(root.is_root());
    assert_eq!(root.parent(), None);
    assert_eq!(root.file_name(), None);
}

#[test]
fn parent_of_a_top_level_entry_is_root() {
    assert_eq!(p("/a").parent(), Some(RemotePath::root()));
    assert_eq!(p("/a/b").parent(), Some(p("/a")));
}

#[test]
fn url_path_escapes_percent_backslash_and_control_names() {
    let path = RemotePath::root()
        .child("50%")
        .unwrap()
        .child("a\\b")
        .unwrap();
    assert_eq!(path.to_url_path(), "/50%25/a%5Cb");
}

#[test]
fn url_path_round_trips_hostile_names() {
    for name in ["50%", "a\\b", "%2F", "ünï cödé", "..."] {
        let path = RemotePath::root().child(name).unwrap();
        assert_eq!(
            RemotePath::from_url_path(&path.to_url_path()),
            Ok(path),
            "{name:?}"
        );
    }
}

#[test]
fn escaped_dot_segments_are_refused_but_literal_ones_navigate() {
    assert_eq!(
        RemotePath::from_url_path("/a/%2E%2E"),
        Err(LocationError::InvalidName)
    );
    assert_eq!(RemotePath::from_url_path("/a/b/..").unwrap(), p("/a"));
}

#[test]
fn escaped_control_character_is_refused() {
    assert_eq!(
        RemotePath::from_url_path("/a%0Ab"),
        Err(LocationError::ControlCharacter)
    );
}

#[test]
fn escaped_slash_is_refused() {
    assert_eq!(
        RemotePath::from_url_path("/a%2Fb"),
        Err(LocationError::InvalidName)
    );
}

#[test]
fn bad_escapes_are_refused() {
    for text in ["/a%", "/a%2", "/a%ZZ", "/a%FF"] {
        assert_eq!(
            RemotePath::from_url_path(text),
            Err(LocationError::InvalidEscape),
            "{text}"
        );
    }
}
