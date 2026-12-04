use super::*;

fn remote(url: &str) -> RemoteLocation {
    url.parse().unwrap()
}

#[test]
fn server_id_accepts_url_safe_characters_only() {
    assert!(ServerId::new("my-host_1.example").is_ok());
    for bad in ["", "a b", "a/b", "a:b", "ä", "a@b"] {
        assert_eq!(
            ServerId::new(bad),
            Err(LocationError::InvalidServerId),
            "{bad:?}"
        );
    }
}

#[test]
fn every_provider_scheme_round_trips() {
    for kind in ProviderKind::ALL {
        assert_eq!(ProviderKind::from_scheme(kind.scheme()), Some(kind));
    }
    assert_eq!(ProviderKind::from_scheme("http"), None);
}

#[test]
fn remote_location_displays_and_parses_back() {
    let loc = remote("sftp://box/home/me/a%25b");
    assert_eq!(loc.to_string(), "sftp://box/home/me/a%25b");
    assert_eq!(loc.path.file_name(), Some("a%b"));
}

#[test]
fn server_only_url_means_root() {
    assert!(remote("s3://bucket").path.is_root());
    assert_eq!(remote("s3://bucket/").to_string(), "s3://bucket/");
}

#[test]
fn parse_errors_name_the_problem() {
    assert_eq!(
        "box/home".parse::<RemoteLocation>(),
        Err(LocationError::MissingScheme)
    );
    assert_eq!(
        "gopher://box/".parse::<RemoteLocation>(),
        Err(LocationError::UnknownScheme("gopher".into()))
    );
    assert_eq!(
        "sftp://bad host/".parse::<RemoteLocation>(),
        Err(LocationError::InvalidServerId)
    );
}

#[test]
fn remote_parent_stops_at_root() {
    let loc = remote("ftp://h/a");
    let parent = loc.parent().unwrap();
    assert_eq!(parent.to_string(), "ftp://h/");
    assert_eq!(parent.parent(), None);
}

#[test]
fn parse_treats_unknown_schemes_and_plain_text_as_local() {
    assert_eq!(
        Location::parse("/tmp/x").unwrap(),
        Location::Local("/tmp/x".into())
    );
    assert_eq!(
        Location::parse("foo://bar").unwrap(),
        Location::Local("foo://bar".into())
    );
    assert!(Location::parse("sftp://box/x").unwrap().is_remote());
}

#[test]
fn parse_propagates_errors_for_known_schemes() {
    assert_eq!(
        Location::parse("sftp://bad host/"),
        Err(LocationError::InvalidServerId)
    );
}

#[test]
fn title_is_last_component_or_whole_root() {
    assert_eq!(Location::parse("sftp://box/a/b").unwrap().title(), "b");
    assert_eq!(
        Location::parse("sftp://box/").unwrap().title(),
        "sftp://box/"
    );
    assert_eq!(Location::Local("/a/b".into()).title(), "b");
    assert_eq!(Location::Local("/".into()).title(), "/");
}

#[test]
fn local_parent_and_accessors() {
    let loc = Location::Local("/a/b".into());
    assert_eq!(loc.parent(), Some(Location::Local("/a".into())));
    assert_eq!(loc.as_local(), Some(Path::new("/a/b")));
    assert!(!loc.is_remote());
    assert_eq!(loc, PathBuf::from("/a/b"));
    assert_ne!(Location::parse("sftp://box/").unwrap(), PathBuf::from("/"));
}

#[test]
fn only_wpd_urls_in_a_path_become_remote() {
    let portable = Location::from(PathBuf::from("wpd://phone/DCIM"));
    assert!(portable.is_remote());
    assert!(!Location::from(PathBuf::from("sftp://box/x")).is_remote());
    assert!(!Location::from(Path::new("/tmp")).is_remote());
    assert!(!Location::from(PathBuf::from("wpd://bad host/")).is_remote());
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
struct State {
    here: Location,
    server: ServerId,
}

#[test]
fn toml_round_trip_keeps_local_and_remote_locations() {
    for here in [
        Location::Local("/home/me".into()),
        Location::parse("webdav://nas/x%25y").unwrap(),
    ] {
        let state = State {
            here,
            server: ServerId::new("nas").unwrap(),
        };
        let text = toml::to_string(&state).unwrap();
        assert_eq!(toml::from_str::<State>(&text).unwrap(), state);
    }
}

#[test]
fn local_location_reads_as_a_plain_path_string() {
    let state: State = toml::from_str("here = \"/home/me\"\nserver = \"a\"").unwrap();
    assert_eq!(state.here, Location::Local("/home/me".into()));
}

#[test]
fn invalid_server_id_fails_to_deserialize() {
    assert!(toml::from_str::<State>("here = \"/x\"\nserver = \"a b\"").is_err());
}
