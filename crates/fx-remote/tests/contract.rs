//! One behavior contract run against every provider whose `FX_TEST_*` variables are set (see docker/remote/test.sh).
//! Behaviors marked "same as local" must observe exactly what `LocalFs` observes.

use fx_core::{
    ByteRange, EntryKind, FileSystem, FsError, FsResult, LocalFs, RemotePath, RemoveMode, ServerId,
};
use fx_remote::{
    FtpSecurity, S3Preset, Secrets, ServerConfig, ServerProfile, WebDavPreset, connect,
};
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

struct Subject {
    name: &'static str,
    fs: Arc<dyn FileSystem>,
    work: RemotePath,
}

impl Subject {
    fn path(&self, name: &str) -> RemotePath {
        self.work.join(name).unwrap()
    }

    fn put(&self, name: &str, bytes: &[u8]) -> FsResult<()> {
        let mut writer = self
            .fs
            .create_new(&self.path(name), Some(bytes.len() as u64))?;
        writer.write_all(bytes)?;
        writer.commit()
    }

    fn get(&self, name: &str, range: ByteRange) -> FsResult<Vec<u8>> {
        let mut bytes = Vec::new();
        self.fs
            .open_read(&self.path(name), range)?
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn names(&self, folder: &RemotePath) -> Vec<String> {
        let listing = self.fs.list(folder).unwrap();
        let mut names: Vec<String> = listing
            .entries
            .iter()
            .map(|e| {
                format!(
                    "{}:{:?}:{:?}",
                    listing.name(e).to_string_lossy(),
                    e.kind,
                    (e.kind == EntryKind::File).then_some(e.size)
                )
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Subject {
    fn drop(&mut self) {
        let _ = self.fs.remove(&self.work, RemoveMode::Tree);
    }
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn required(name: &str) -> String {
    variable(name).unwrap_or_else(|| panic!("{name} is not set"))
}

fn profile(config: ServerConfig, base: &str) -> ServerProfile {
    ServerProfile {
        id: ServerId::new("contract").unwrap(),
        name: "contract".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::new(base).unwrap(),
        config,
    }
}

fn port(prefix: &str) -> Option<u16> {
    variable(&format!("{prefix}_PORT")).map(|p| p.parse().unwrap())
}

fn configured(prefix: &str) -> Option<(ServerProfile, Secrets)> {
    let address = match prefix {
        "FX_TEST_WEBDAV" => "ADDRESS",
        "FX_TEST_S3" => "ENDPOINT",
        _ => "HOST",
    };
    variable(&format!("{prefix}_{address}"))?;
    let base = variable(&format!("{prefix}_BASE")).unwrap_or_else(|| "/".to_owned());
    let key = |name: &str| required(&format!("{prefix}_{name}"));
    let (config, secrets) = match prefix {
        "FX_TEST_SFTP" => (
            ServerConfig::Ssh {
                host_or_alias: variable("FX_TEST_SFTP_HOST")?,
                port: port(prefix),
            },
            Secrets::new(),
        ),
        "FX_TEST_FTP" => (
            ServerConfig::Ftp {
                host: variable("FX_TEST_FTP_HOST")?,
                port: port(prefix),
                security: FtpSecurity::Explicit,
                user: key("USER"),
                anonymous: false,
                root: String::new(),
            },
            Secrets::new().with("password", &key("PASSWORD")),
        ),
        "FX_TEST_WEBDAV" => (
            ServerConfig::WebDav {
                preset: WebDavPreset::Generic,
                address: variable("FX_TEST_WEBDAV_ADDRESS")?,
                user: key("USER"),
                anonymous: false,
                root: String::new(),
            },
            Secrets::new().with("password", &key("PASSWORD")),
        ),
        _ => (
            ServerConfig::S3 {
                preset: S3Preset::MinIO,
                bucket: key("BUCKET"),
                region: String::new(),
                endpoint: variable("FX_TEST_S3_ENDPOINT")?,
                account_id: String::new(),
                access_key_id: key("KEY"),
                temporary: false,
                prefix: String::new(),
            },
            Secrets::new().with("secret_access_key", &key("SECRET")),
        ),
    };
    Some((profile(config, &base), secrets))
}

fn fresh_folder(fs: &dyn FileSystem, base: &RemotePath) -> RemotePath {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let work = base
        .child(&format!(
            "fxc-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
        .unwrap();
    fs.mkdir(&work).unwrap();
    work
}

fn remote_subjects() -> Vec<Subject> {
    let providers = [
        ("sftp", "FX_TEST_SFTP"),
        ("ftp", "FX_TEST_FTP"),
        ("webdav", "FX_TEST_WEBDAV"),
        ("s3", "FX_TEST_S3"),
    ];
    providers
        .into_iter()
        .filter(|(name, _)| variable("FX_TEST_ONLY").is_none_or(|only| only == *name))
        .filter_map(|(name, prefix)| {
            let (profile, secrets) = configured(prefix)?;
            let fs = connect(&profile, &secrets).unwrap_or_else(|e| panic!("{name}: {e}"));
            let work = fresh_folder(fs.as_ref(), &profile.starting_folder);
            Some(Subject { name, fs, work })
        })
        .collect()
}

struct Local {
    subject: Subject,
    _dir: tempfile::TempDir,
}

fn local_subject() -> Local {
    let dir = tempfile::tempdir().unwrap();
    let work = LocalFs::remote_path(dir.path()).unwrap();
    let subject = Subject {
        name: "local",
        fs: Arc::new(LocalFs),
        work,
    };
    Local { subject, _dir: dir }
}

fn kind_of(result: &FsResult<()>) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(e) => format!("{e:?}")
            .split(['(', ' '])
            .next()
            .unwrap()
            .to_owned(),
    }
}

/// Runs `observe` on every configured provider and on a local folder and requires equal observations.
fn same_as_local(observe: fn(&Subject) -> Vec<String>) {
    let expected = observe(&local_subject().subject);
    for remote in remote_subjects() {
        assert_eq!(
            observe(&remote),
            expected,
            "{} differs from LocalFs",
            remote.name
        );
    }
}

fn each_remote(check: fn(&Subject)) {
    remote_subjects().iter().for_each(check);
}

#[test]
fn list_and_stat_report_kind_and_size() {
    same_as_local(|s| {
        s.put("a.txt", b"hello").unwrap();
        s.fs.mkdir(&s.path("sub")).unwrap();
        let stat = s.fs.stat(&s.path("a.txt")).unwrap();
        let dir = s.fs.stat(&s.path("sub")).unwrap();
        let missing = s.fs.stat(&s.path("none")).map(|_| ());
        let mut seen = s.names(&s.work);
        seen.push(format!(
            "{:?} {:?} {:?} {}",
            stat.kind,
            stat.size,
            dir.kind,
            kind_of(&missing)
        ));
        seen
    });
}

#[test]
fn ranged_reads_return_exactly_the_window() {
    same_as_local(|s| {
        let data: Vec<u8> = (0..100u8).collect();
        s.put("r.bin", &data).unwrap();
        [
            (0, None),
            (10, Some(5)),
            (95, None),
            (99, Some(50)),
            (100, None),
        ]
        .into_iter()
        .map(|(start, len)| format!("{:?}", s.get("r.bin", ByteRange { start, len }).unwrap()))
        .collect()
    });
}

#[test]
fn create_new_refuses_an_existing_path() {
    same_as_local(|s| {
        s.put("x", b"1").unwrap();
        let again = s.put("x", b"2");
        vec![
            kind_of(&again),
            format!("{:?}", s.get("x", ByteRange::FULL).unwrap()),
        ]
    });
}

#[test]
fn a_dropped_writer_publishes_nothing_and_a_committed_one_everything() {
    same_as_local(|s| {
        let mut dropped = s.fs.create_new(&s.path("d"), None).unwrap();
        dropped.write_all(b"partial").unwrap();
        drop(dropped);
        let after_drop = s.fs.stat(&s.path("d")).map(|_| ());
        s.put("c", b"whole").unwrap();
        vec![
            kind_of(&after_drop),
            format!("{:?}", s.get("c", ByteRange::FULL).unwrap()),
        ]
    });
}

#[test]
fn mkdir_refuses_an_existing_path() {
    same_as_local(|s| {
        let first = s.fs.mkdir(&s.path("m"));
        let second = s.fs.mkdir(&s.path("m"));
        vec![kind_of(&first), kind_of(&second)]
    });
}

fn rename_observations(s: &Subject) -> Vec<String> {
    s.put("from", b"f").unwrap();
    s.put("taken", b"t").unwrap();
    let blocked = s.fs.rename(&s.path("from"), &s.path("taken"));
    let moved = s.fs.rename(&s.path("from"), &s.path("to"));
    let gone = s.fs.stat(&s.path("from")).map(|_| ());
    vec![
        kind_of(&blocked),
        kind_of(&moved),
        kind_of(&gone),
        format!("{:?}", s.get("to", ByteRange::FULL).unwrap()),
        format!("{:?}", s.get("taken", ByteRange::FULL).unwrap()),
    ]
}

#[test]
fn rename_moves_and_never_replaces_where_the_provider_renames() {
    let expected = rename_observations(&local_subject().subject);
    for remote in remote_subjects() {
        if remote.fs.caps().rename {
            assert_eq!(
                rename_observations(&remote),
                expected,
                "{} differs from LocalFs",
                remote.name
            );
            continue;
        }
        let refused = remote.fs.rename(&remote.path("a"), &remote.path("b"));
        assert!(
            matches!(refused, Err(FsError::Unsupported)),
            "{}",
            remote.name
        );
    }
}

#[test]
fn remove_modes_differ_in_what_they_accept() {
    same_as_local(|s| {
        s.put("f", b"1").unwrap();
        s.fs.mkdir(&s.path("full")).unwrap();
        s.put("full/inner", b"2").unwrap();
        s.fs.mkdir(&s.path("empty")).unwrap();
        let results = [
            s.fs.remove(&s.path("f"), RemoveMode::File),
            s.fs.remove(&s.path("full"), RemoveMode::EmptyDir),
            s.fs.remove(&s.path("empty"), RemoveMode::EmptyDir),
            s.fs.remove(&s.path("full"), RemoveMode::Tree),
            s.fs.remove(&s.path("f"), RemoveMode::File),
        ];
        let mut seen: Vec<String> = results
            .iter()
            .map(|r| match r {
                Ok(()) => "ok".to_owned(),
                Err(FsError::NotFound) => "NotFound".to_owned(),
                Err(_) => "refused".to_owned(),
            })
            .collect();
        seen.extend(s.names(&s.work));
        seen
    });
}

#[test]
fn awkward_names_survive_a_round_trip() {
    same_as_local(|s| {
        let name = "ünï cödé #1 %20 &.txt";
        s.put(name, b"u").unwrap();
        let mut seen = s.names(&s.work);
        seen.push(format!("{:?}", s.get(name, ByteRange::FULL).unwrap()));
        seen
    });
}

#[test]
fn an_empty_file_commits_with_size_zero() {
    same_as_local(|s| {
        s.put("e", b"").unwrap();
        vec![format!("{:?}", s.fs.stat(&s.path("e")).unwrap().size)]
    });
}

#[test]
fn a_multi_megabyte_file_streams_back_intact() {
    each_remote(|s| {
        let data: Vec<u8> = (0..3 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        s.put("big", &data).unwrap();
        assert_eq!(s.get("big", ByteRange::FULL).unwrap(), data, "{}", s.name);
    });
}

#[test]
fn server_copy_duplicates_without_touching_the_source() {
    each_remote(|s| {
        if !s.fs.caps().server_copy {
            return;
        }
        s.put("src", b"copy me").unwrap();
        s.fs.server_copy(&s.path("src"), &s.path("dup")).unwrap();
        assert_eq!(
            s.get("dup", ByteRange::FULL).unwrap(),
            b"copy me",
            "{}",
            s.name
        );
        assert_eq!(
            s.get("src", ByteRange::FULL).unwrap(),
            b"copy me",
            "{}",
            s.name
        );
    });
}

#[test]
fn server_move_relocates_the_file() {
    each_remote(|s| {
        if !s.fs.caps().server_move {
            return;
        }
        s.put("src", b"move me").unwrap();
        s.fs.server_move(&s.path("src"), &s.path("dst")).unwrap();
        assert_eq!(
            s.get("dst", ByteRange::FULL).unwrap(),
            b"move me",
            "{}",
            s.name
        );
        assert!(
            matches!(s.fs.stat(&s.path("src")), Err(FsError::NotFound)),
            "{}",
            s.name
        );
    });
}
