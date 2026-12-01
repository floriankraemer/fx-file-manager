//! Archives end to end on temp dirs: create, list, extract, and hostile or broken input.

use fx_core::{
    ArchiveFormat, ArchiveLimits, CreateRequest, EntryKind, ExtractRequest, Level, ListError,
    ListOptions, Listed, Summary, compress, extract, list_dir, split_archive_path,
};
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tempfile::{TempDir, tempdir};
use zip::write::{SimpleFileOptions, ZipWriter};

const FORMATS: [ArchiveFormat; 4] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
];

fn old_time() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000)
}

/// (name, content); a name ending in `/` is a folder.
type Entries<'a> = &'a [(&'a str, &'a [u8])];

fn zip_bytes(entries: Entries) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, content) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn tar_header(kind: tar::EntryType, name: &str, link: &str, size: usize) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(kind);
    header.set_size(size as u64);
    header.set_mode(0o644);
    header.set_mtime(1_600_000_000);
    // Written raw: the builder refuses the hostile names these tests need.
    let raw = header.as_old_mut();
    raw.name[..name.len()].copy_from_slice(name.as_bytes());
    raw.linkname[..link.len()].copy_from_slice(link.as_bytes());
    header.set_cksum();
    header
}

fn tar_bytes(entries: Entries) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (name, content) in entries {
        let kind = if name.ends_with('/') {
            tar::EntryType::Directory
        } else {
            tar::EntryType::Regular
        };
        let header = tar_header(kind, name, "", content.len());
        tar.append(&header, *content).unwrap();
    }
    tar.into_inner().unwrap()
}

fn compressed(format: ArchiveFormat, tar: Vec<u8>) -> Vec<u8> {
    match format {
        ArchiveFormat::TarGz => {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
            gz.write_all(&tar).unwrap();
            gz.finish().unwrap()
        }
        ArchiveFormat::TarZst => zstd::encode_all(tar.as_slice(), 3).unwrap(),
        _ => tar,
    }
}

fn build(format: ArchiveFormat, entries: Entries) -> Vec<u8> {
    match format {
        ArchiveFormat::Zip => zip_bytes(entries),
        _ => compressed(format, tar_bytes(entries)),
    }
}

/// A temp dir holding `a.<ext>` with `bytes` and an empty folder `out`.
struct Fixture {
    dir: TempDir,
    archive: PathBuf,
    out: PathBuf,
}

impl Fixture {
    fn new(format: ArchiveFormat, bytes: &[u8]) -> Self {
        let dir = tempdir().unwrap();
        let archive = dir.path().join(format!("a.{}", format.extension()));
        fs::write(&archive, bytes).unwrap();
        let out = dir.path().join("out");
        fs::create_dir(&out).unwrap();
        Self { dir, archive, out }
    }

    fn request(&self) -> ExtractRequest {
        ExtractRequest {
            archive: self.archive.clone(),
            base: PathBuf::new(),
            entries: Vec::new(),
            dest: self.out.clone(),
            folder: None,
            limits: ArchiveLimits::default(),
        }
    }

    fn extract(&self) -> Summary {
        extract(self.request(), || {}).join()
    }
}

/// Every path below `root`, relative, with `/` after folders.
fn tree(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_str().unwrap();
            let mut rel = rel.replace('\\', "/");
            if path.symlink_metadata().unwrap().is_dir() {
                rel.push('/');
                pending.push(path.clone());
            }
            out.push(rel);
        }
    }
    out.sort();
    out
}

fn list(path: &Path) -> Result<Listed, ListError> {
    list_dir(path, &ListOptions::default())
}

fn names(listed: &Listed) -> Vec<(String, EntryKind, Option<u64>)> {
    let l = &listed.listing;
    l.entries
        .iter()
        .map(|e| (l.name(e).to_string_lossy().into_owned(), e.kind, e.size))
        .collect()
}

fn messages(summary: &Summary) -> String {
    let all: Vec<String> = summary.errors.iter().map(ToString::to_string).collect();
    all.join("\n")
}

fn source_tree(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("sub/empty")).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("sub/b.bin"), vec![7; 300_000]).unwrap();
    fs::write(src.join(".hidden"), "").unwrap();
    let file = File::options().write(true).open(src.join("a.txt")).unwrap();
    file.set_modified(old_time()).unwrap();
    src
}

fn create(sources: Vec<PathBuf>, archive: PathBuf, format: ArchiveFormat, level: Level) -> Summary {
    let request = CreateRequest {
        sources,
        archive,
        format,
        level,
    };
    compress(request, || {}).join()
}

#[test]
fn created_archives_list_and_extract_back() {
    for format in FORMATS {
        for level in [Level::Store, Level::Normal] {
            round_trip(format, level);
        }
    }
}

fn round_trip(format: ArchiveFormat, level: Level) {
    let t = tempdir().unwrap();
    let src = source_tree(t.path());
    let archive = t.path().join(format!("a.{}", format.extension()));
    let made = create(vec![src.clone()], archive.clone(), format, level);
    assert_eq!(
        (made.error_count(), made.files, made.items_done),
        (0, 3, 1),
        "{format:?}"
    );

    let root = list(&archive).unwrap();
    assert_eq!(names(&root), [("src".into(), EntryKind::Dir, None)]);
    let inside = list(&archive.join("src")).unwrap();
    assert_eq!(
        names(&inside),
        [
            ("sub".into(), EntryKind::Dir, None),
            (".hidden".into(), EntryKind::File, Some(0)),
            ("a.txt".into(), EntryKind::File, Some(5)),
        ],
        "{format:?}"
    );
    assert!(inside.listing.entries[1].hidden);
    assert_eq!(inside.listing.entries[2].modified, Some(old_time()));

    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    let request = ExtractRequest {
        archive,
        base: PathBuf::new(),
        entries: Vec::new(),
        dest: out.clone(),
        folder: None,
        limits: ArchiveLimits::default(),
    };
    let done = extract(request, || {}).join();
    assert_eq!(messages(&done), "", "{format:?}");
    assert_eq!((done.files, done.bytes), (3, 300_005), "{format:?}");
    assert_eq!(
        tree(&out),
        tree(t.path().join("src").parent().unwrap())
            .iter()
            .filter(|p| p.starts_with("src/"))
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(
        fs::read(out.join("src/sub/b.bin")).unwrap(),
        vec![7; 300_000]
    );
    let modified = fs::metadata(out.join("src/a.txt")).unwrap().modified();
    assert_eq!(modified.unwrap(), old_time(), "{format:?}");
}

#[cfg(unix)]
#[test]
fn links_are_stored_as_links_and_not_extracted() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    for format in FORMATS {
        let t = tempdir().unwrap();
        let src = t.path().join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("run"), "x").unwrap();
        fs::set_permissions(src.join("run"), fs::Permissions::from_mode(0o4750)).unwrap();
        symlink("/etc/passwd", src.join("link")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(src.join("sock")).unwrap();
        let archive = t.path().join(format!("a.{}", format.extension()));
        let made = create(vec![src], archive.clone(), format, Level::Fast);
        assert_eq!((made.error_count(), made.skipped), (0, 1), "{format:?}");

        let listed = list(&archive.join("src")).unwrap();
        assert_eq!(names(&listed)[0].1, EntryKind::Symlink, "{format:?}");

        let out = t.path().join("out");
        fs::create_dir(&out).unwrap();
        let request = ExtractRequest {
            archive,
            base: "src".into(),
            entries: Vec::new(),
            dest: out.clone(),
            folder: None,
            limits: ArchiveLimits::default(),
        };
        let done = extract(request, || {}).join();
        assert_eq!((done.error_count(), done.skipped), (0, 1), "{format:?}");
        assert_eq!(tree(&out), ["run"]);
        let mode = fs::metadata(out.join("run")).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o750, "{format:?}");
    }
}

#[test]
fn the_archive_being_written_is_not_put_into_itself() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("a"), "a").unwrap();
    let archive = t.path().join("self.zip");
    let made = create(
        vec![t.path().to_path_buf()],
        archive.clone(),
        ArchiveFormat::Zip,
        Level::Normal,
    );
    assert_eq!(made.error_count(), 0);
    let root = &names(&list(&archive).unwrap())[0].0;
    assert_eq!(names(&list(&archive.join(root)).unwrap()).len(), 1);
}

#[test]
fn creating_never_overwrites() {
    let t = tempdir().unwrap();
    let src = source_tree(t.path());
    let archive = t.path().join("a.zip");
    fs::write(&archive, "precious").unwrap();
    let made = create(vec![src], archive.clone(), ArchiveFormat::Zip, Level::Best);
    assert_eq!((made.error_count(), made.items_done), (1, 0));
    assert_eq!(fs::read_to_string(archive).unwrap(), "precious");
    assert_eq!(fs::read_dir(t.path()).unwrap().count(), 2);
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_zip_cannot_store_is_reported() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let t = tempdir().unwrap();
    let src = t.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join(OsString::from_vec(b"bad\xff".to_vec())), "x").unwrap();
    fs::write(src.join("good"), "x").unwrap();
    for (format, errors, kept) in [(ArchiveFormat::Zip, 1, 1), (ArchiveFormat::Tar, 0, 2)] {
        let archive = t.path().join(format!("a.{}", format.extension()));
        let made = create(vec![src.clone()], archive.clone(), format, Level::Normal);
        assert_eq!(made.error_count(), errors, "{format:?}");
        assert_eq!(list(&archive.join("src")).unwrap().listing.len(), kept);
    }
}

#[test]
fn implied_folders_are_listed_and_inner_paths_have_list_errors() {
    for format in FORMATS {
        let f = Fixture::new(
            format,
            &build(format, &[("x/y/z.txt", b"zz"), ("./w", b"")]),
        );
        let root = list(&f.archive).unwrap();
        assert_eq!(
            names(&root),
            [
                ("x".into(), EntryKind::Dir, None),
                ("w".into(), EntryKind::File, Some(0)),
            ],
            "{format:?}"
        );
        assert_eq!(names(&list(&f.archive.join("x/y")).unwrap()).len(), 1);
        let missing = list(&f.archive.join("nope"));
        assert!(matches!(missing, Err(ListError::NotFound(_))), "{format:?}");
        let file = list(&f.archive.join("x/y/z.txt"));
        assert!(
            matches!(file, Err(ListError::NotADirectory(_))),
            "{format:?}"
        );
        let (archive, inner) = split_archive_path(&f.archive.join("x/y")).unwrap();
        assert_eq!((archive, inner), (f.archive.clone(), PathBuf::from("x/y")));
    }
}

#[test]
fn a_changed_archive_is_listed_anew() {
    let f = Fixture::new(ArchiveFormat::Zip, &zip_bytes(&[("one", b"1")]));
    assert_eq!(list(&f.archive).unwrap().listing.len(), 1);
    fs::write(&f.archive, zip_bytes(&[("one", b"1"), ("two", b"2")])).unwrap();
    assert_eq!(list(&f.archive).unwrap().listing.len(), 2);
}

#[test]
fn a_selection_is_extracted_relative_to_its_folder() {
    let entries: Entries = &[
        ("top", b"t"),
        ("d/keep/one", b"1"),
        ("d/file", b"f"),
        ("d/other", b"o"),
    ];
    for format in FORMATS {
        let f = Fixture::new(format, &build(format, entries));
        let request = ExtractRequest {
            base: "d".into(),
            entries: vec!["keep".into(), "file".into(), "gone".into()],
            ..f.request()
        };
        let done = extract(request, || {}).join();
        assert_eq!(tree(&f.out), ["file", "keep/", "keep/one"], "{format:?}");
        assert_eq!((done.items, done.error_count()), (3, 1), "{format:?}");
        assert!(messages(&done).contains("no such entry"));
    }
}

#[test]
fn existing_names_are_never_overwritten_or_merged() {
    let f = Fixture::new(
        ArchiveFormat::Zip,
        &zip_bytes(&[("d/x", b"new"), ("f", b"new")]),
    );
    fs::create_dir(f.out.join("d")).unwrap();
    fs::write(f.out.join("f"), "old").unwrap();
    assert_eq!(f.extract().error_count(), 0);
    assert_eq!(tree(&f.out), ["d (2)/", "d (2)/x", "d/", "f", "f (2)"]);
    assert_eq!(fs::read_to_string(f.out.join("f")).unwrap(), "old");
}

#[test]
fn extracting_into_a_new_folder_does_not_merge_into_an_existing_one() {
    let f = Fixture::new(ArchiveFormat::Tar, &tar_bytes(&[("x", b"x")]));
    fs::create_dir(f.out.join("a")).unwrap();
    let request = ExtractRequest {
        folder: Some("a".into()),
        ..f.request()
    };
    assert_eq!(extract(request, || {}).join().error_count(), 0);
    assert_eq!(tree(&f.out), ["a (2)/", "a (2)/x", "a/"]);
}

#[test]
fn traversal_entries_are_skipped_and_reported() {
    let hostile = [
        "../up",
        "d/../../up",
        "/tmp/fx-absolute",
        "C:/drive",
        "..\\back",
    ];
    for format in [ArchiveFormat::Zip, ArchiveFormat::Tar] {
        for name in hostile {
            let f = Fixture::new(format, &build(format, &[(name, b"evil"), ("ok", b"ok")]));
            let done = f.extract();
            assert_eq!(tree(&f.out), ["ok"], "{format:?} {name}");
            assert_eq!(tree(f.dir.path()).len(), 3, "{format:?} {name}");
            assert_eq!((done.error_count(), done.skipped), (1, 1), "{name}");
            assert_eq!(list(&f.archive).unwrap().listing.len(), 1, "{name}");
        }
    }
}

/// A link entry pointing outside, then an entry below it.
#[test]
fn links_planted_by_the_archive_are_not_followed() {
    for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
        let outside = tempdir().unwrap();
        let target = outside.path().to_str().unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        tar.append(&tar_header(kind, "link", target, 0), &b""[..])
            .unwrap();
        let file = tar_header(tar::EntryType::Regular, "link/evil", "", 4);
        tar.append(&file, &b"evil"[..]).unwrap();
        let fifo = tar_header(tar::EntryType::Fifo, "pipe", "", 0);
        tar.append(&fifo, &b""[..]).unwrap();
        let f = Fixture::new(ArchiveFormat::Tar, &tar.into_inner().unwrap());

        let done = f.extract();
        assert_eq!(tree(&f.out), ["link/", "link/evil"], "{kind:?}");
        assert_eq!(done.skipped, 2, "{kind:?}");
        assert!(tree(outside.path()).is_empty(), "{kind:?}");
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.add_symlink("link", "/etc", options).unwrap();
    zip.start_file("link/evil", options).unwrap();
    let f = Fixture::new(ArchiveFormat::Zip, &zip.finish().unwrap().into_inner());
    assert_eq!(f.extract().skipped, 1);
    assert_eq!(tree(&f.out), ["link/", "link/evil"]);
}

#[test]
fn each_limit_aborts_and_removes_what_was_created() {
    let zeros = vec![0u8; 4 << 20];
    let entries: Entries = &[("d/small", b"s"), ("d/zeros", &zeros), ("more", b"m")];
    // zstd shrinks zeros far past the default ratio, which would mask the other limits.
    let defaults = ArchiveLimits {
        max_ratio: u64::MAX,
        ratio_floor: 1 << 20,
        ..ArchiveLimits::default()
    };
    let cases = [
        (
            ArchiveLimits {
                max_total_bytes: 1 << 20,
                ..defaults
            },
            "max_total_gib",
        ),
        (
            ArchiveLimits {
                max_entries: 2,
                ..defaults
            },
            "max_entries",
        ),
        (
            ArchiveLimits {
                max_ratio: 10,
                ..defaults
            },
            "max_ratio",
        ),
    ];
    for format in [
        ArchiveFormat::Zip,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarZst,
    ] {
        for (limits, name) in cases {
            let f = Fixture::new(format, &build(format, entries));
            fs::write(f.out.join("mine"), "keep").unwrap();
            let request = ExtractRequest {
                limits,
                ..f.request()
            };
            let done = extract(request, || {}).join();
            assert!(messages(&done).contains(name), "{format:?} {done:?}");
            assert_eq!(done.items_done, 0);
            assert_eq!(tree(&f.out), ["mine"], "{format:?} {name}");
        }
    }
}

#[test]
fn the_ratio_also_covers_entries_that_are_not_selected() {
    let zeros = vec![0u8; 8 << 20];
    let entries: Entries = &[("bomb", &zeros), ("wanted", b"w")];
    let f = Fixture::new(
        ArchiveFormat::TarZst,
        &build(ArchiveFormat::TarZst, entries),
    );
    let request = ExtractRequest {
        entries: vec!["wanted".into()],
        limits: ArchiveLimits {
            max_ratio: 10,
            ratio_floor: 1 << 20,
            ..ArchiveLimits::default()
        },
        ..f.request()
    };
    let done = extract(request, || {}).join();
    assert!(messages(&done).contains("max_ratio"), "{done:?}");
    assert!(tree(&f.out).is_empty());
}

/// Sets the "encrypted" flag bit in the local and central headers.
fn mark_encrypted(mut zip: Vec<u8>) -> Vec<u8> {
    for i in 0..zip.len() - 10 {
        match &zip[i..i + 4] {
            b"PK\x03\x04" => zip[i + 6] |= 1,
            b"PK\x01\x02" => zip[i + 8] |= 1,
            _ => {}
        }
    }
    zip
}

#[test]
fn encrypted_zips_say_so() {
    let f = Fixture::new(
        ArchiveFormat::Zip,
        &mark_encrypted(zip_bytes(&[("s", b"secret")])),
    );
    assert_eq!(list(&f.archive).unwrap().listing.len(), 1);
    let done = f.extract();
    assert!(
        messages(&done).contains("encrypted archives are not supported"),
        "{done:?}"
    );
    assert!(tree(&f.out).is_empty());
}

#[test]
fn corrupt_and_truncated_archives_are_readable_errors() {
    let payload: Vec<u8> = (0..100_000u32).flat_map(u32::to_le_bytes).collect();
    for format in FORMATS {
        let whole = build(format, &[("data", &payload)]);
        let cut = whole[..whole.len() / 2].to_vec();
        for bytes in [vec![b'?'; 2000], cut] {
            let f = Fixture::new(format, &bytes);
            let error = list(&f.archive).unwrap_err().to_string();
            assert!(error.contains("not a valid"), "{format:?}: {error}");
            let done = f.extract();
            assert!(done.error_count() > 0, "{format:?}");
            assert!(tree(&f.out).is_empty(), "{format:?}: {:?}", tree(&f.out));
        }
    }
}

#[test]
fn a_damaged_zip_entry_does_not_stop_the_others() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, content) in [("bad", "AAAAAAAA"), ("good", "BBBB")] {
        zip.start_file(name, stored).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    let mut bytes = zip.finish().unwrap().into_inner();
    let at = bytes.windows(8).position(|w| w == b"AAAAAAAA").unwrap();
    bytes[at] = b'X';
    let f = Fixture::new(ArchiveFormat::Zip, &bytes);
    assert_eq!(f.extract().error_count(), 1);
    assert_eq!(tree(&f.out), ["good"]);
}

#[test]
fn cancelling_ends_with_a_cancelled_summary() {
    let zeros = vec![0u8; 64 << 20];
    let f = Fixture::new(ArchiveFormat::Zip, &zip_bytes(&[("big", &zeros)]));
    let transfer = extract(f.request(), || {});
    transfer.handle().cancel();
    let done = transfer.join();
    // The job may have won the race; either way nothing partial may remain.
    if done.cancelled {
        assert_eq!(done.error_count(), 0);
        assert!(tree(&f.out).is_empty());
    }
}

/// `cargo test --release -p fx-core --test archive -- --ignored --nocapture`
#[test]
#[ignore = "benchmark"]
fn bench_listing_100k_entries() {
    let names: Vec<String> = (0..100_000)
        .map(|i| format!("dir{:03}/file{i:06}.txt", i % 100))
        .collect();
    let entries: Vec<(&str, &[u8])> = names
        .iter()
        .map(|n| (n.as_str(), &b"content\n"[..]))
        .collect();
    for format in [ArchiveFormat::Zip, ArchiveFormat::TarGz] {
        let f = Fixture::new(format, &build(format, &entries));
        let time = |path: &Path| {
            let start = Instant::now();
            let len = list(path).unwrap().listing.len();
            (start.elapsed(), len)
        };
        let first = time(&f.archive);
        let cached = time(&f.archive);
        let folder = time(&f.archive.join("dir042"));
        println!(
            "{format:?}: first {:?}, cached root {:?}, cached folder of {} {:?}",
            first.0, cached.0, folder.1, folder.0
        );
    }
}

/// A tar of raw entries: (type, name, content).
fn raw_tar(entries: &[(tar::EntryType, &str, &[u8])]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (kind, name, content) in entries {
        let header = tar_header(*kind, name, "", content.len());
        tar.append(&header, *content).unwrap();
    }
    tar.into_inner().unwrap()
}

#[test]
fn oversized_tar_header_data_is_refused() {
    use tar::EntryType as T;
    let huge = vec![b'a'; 4 << 20];
    for kind in [T::GNULongName, T::GNULongLink, T::XHeader] {
        let tar = raw_tar(&[(kind, "././@LongLink", &huge), (T::Regular, "x", b"x")]);
        for format in [ArchiveFormat::Tar, ArchiveFormat::TarGz] {
            let f = Fixture::new(format, &compressed(format, tar.clone()));
            let error = list(&f.archive).unwrap_err().to_string();
            assert!(
                error.contains("not a valid"),
                "{kind:?} {format:?}: {error}"
            );
            assert!(f.extract().error_count() > 0, "{kind:?} {format:?}");
            assert!(tree(&f.out).is_empty(), "{kind:?} {format:?}");
        }
    }
}

#[test]
fn large_entries_do_not_use_up_the_header_allowance() {
    let big = vec![1u8; 3 << 20];
    let long = "n".repeat(200);
    let entries: Entries = &[("big", &big), ("more", &big)];
    for format in [ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let mut tar = tar::Builder::new(tar_bytes(entries)[..2 * (512 + big.len())].to_vec());
        let mut header = tar_header(tar::EntryType::Regular, "", "", 1);
        tar.append_data(&mut header, &long, &b"x"[..]).unwrap();
        let f = Fixture::new(format, &compressed(format, tar.into_inner().unwrap()));
        assert_eq!(list(&f.archive).unwrap().listing.len(), 3, "{format:?}");
        let request = ExtractRequest {
            entries: vec![long.clone().into()],
            ..f.request()
        };
        assert_eq!(messages(&extract(request, || {}).join()), "", "{format:?}");
    }
}

#[test]
fn overlong_names_are_skipped() {
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar_header(tar::EntryType::Regular, "", "", 1);
    let long = ["d"; 200].map(|d| d.repeat(30)).join("/");
    tar.append_data(&mut header, long, &b"x"[..]).unwrap();
    let f = Fixture::new(ArchiveFormat::Tar, &tar.into_inner().unwrap());
    assert_eq!(list(&f.archive).unwrap().listing.len(), 0);
    assert_eq!(f.extract().skipped, 1);
    assert!(tree(&f.out).is_empty());
}

#[test]
fn implied_folders_count_against_the_entry_limit() {
    for format in FORMATS {
        let f = Fixture::new(format, &build(format, &[("a/b/c/d/e/f", b"x")]));
        let request = ExtractRequest {
            limits: ArchiveLimits {
                max_entries: 3,
                ..ArchiveLimits::default()
            },
            ..f.request()
        };
        let done = extract(request, || {}).join();
        assert!(
            messages(&done).contains("max_entries"),
            "{format:?} {done:?}"
        );
        assert!(tree(&f.out).is_empty(), "{format:?}");
    }
}

/// A GNU sparse entry: `size` bytes of holes, no stored data.
fn sparse_tar(size: u64) -> Vec<u8> {
    let octal = |field: &mut [u8; 12], v: u64| {
        field[..11].copy_from_slice(format!("{v:011o}").as_bytes());
    };
    let mut header = tar_header(tar::EntryType::GNUSparse, "sparse", "", 0);
    let gnu = header.as_gnu_mut().unwrap();
    octal(&mut gnu.realsize, size);
    octal(&mut gnu.sparse[0].offset, size);
    octal(&mut gnu.sparse[0].numbytes, 0);
    header.set_cksum();
    let mut tar = tar::Builder::new(Vec::new());
    tar.append(&header, &b""[..]).unwrap();
    tar.into_inner().unwrap()
}

#[test]
fn a_tar_with_a_sparse_file_is_not_truncated() {
    let f = Fixture::new(ArchiveFormat::Tar, &sparse_tar(1 << 20));
    assert_eq!(list(&f.archive).unwrap().listing.len(), 1);
    assert_eq!(messages(&f.extract()), "");
    assert_eq!(fs::metadata(f.out.join("sparse")).unwrap().len(), 1 << 20);
}

#[test]
fn git_global_headers_are_not_entries() {
    use tar::EntryType as T;
    let tar = raw_tar(&[
        (T::XGlobalHeader, "pax_global_header", b"12 comment=x\n"),
        (T::Regular, "a", b"a"),
    ]);
    for format in [ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let f = Fixture::new(format, &compressed(format, tar.clone()));
        assert_eq!(list(&f.archive).unwrap().listing.len(), 1, "{format:?}");
        let request = ExtractRequest {
            limits: ArchiveLimits {
                max_entries: 1,
                ..ArchiveLimits::default()
            },
            ..f.request()
        };
        let done = extract(request, || {}).join();
        assert_eq!((messages(&done), done.skipped), (String::new(), 0));
        assert_eq!(tree(&f.out), ["a"], "{format:?}");
    }
}

#[test]
fn unsafe_names_outside_the_selection_are_not_reported() {
    let entries: Entries = &[
        ("../up", b"e"),
        ("/abs", b"e"),
        ("other/../../up", b"e"),
        ("d/skip/../x", b"e"),
        ("d/wanted", b"w"),
    ];
    for format in [ArchiveFormat::Zip, ArchiveFormat::Tar] {
        let f = Fixture::new(format, &build(format, entries));
        let request = ExtractRequest {
            base: "d".into(),
            entries: vec!["wanted".into()],
            ..f.request()
        };
        let done = extract(request, || {}).join();
        assert_eq!(
            (messages(&done), done.skipped),
            (String::new(), 0),
            "{format:?}"
        );
        assert_eq!(tree(&f.out), ["wanted"], "{format:?}");
    }
}

#[cfg(unix)]
#[test]
fn extracted_modes_are_never_writable_by_others() {
    use std::os::unix::fs::PermissionsExt;
    let mut tar = tar::Builder::new(Vec::new());
    for (kind, name) in [
        (tar::EntryType::Directory, "d/"),
        (tar::EntryType::Regular, "d/f"),
    ] {
        let mut header = tar_header(kind, name, "", 0);
        header.set_mode(0o6777);
        header.set_cksum();
        tar.append(&header, &b""[..]).unwrap();
    }
    let f = Fixture::new(ArchiveFormat::Tar, &tar.into_inner().unwrap());
    assert_eq!(messages(&f.extract()), "");
    for name in ["d", "d/f"] {
        let mode = fs::metadata(f.out.join(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o755, "{name}");
    }
}

#[test]
fn a_dotted_folder_name_keeps_its_dots_when_numbered() {
    let f = Fixture::new(ArchiveFormat::Zip, &zip_bytes(&[("v.1/x", b"x")]));
    fs::create_dir(f.out.join("app-1.2")).unwrap();
    fs::create_dir(f.out.join("v.1")).unwrap();
    let into_folder = ExtractRequest {
        folder: Some("app-1.2".into()),
        ..f.request()
    };
    assert_eq!(extract(into_folder, || {}).join().error_count(), 0);
    assert_eq!(f.extract().error_count(), 0);
    assert_eq!(
        tree(&f.out),
        [
            "app-1.2 (2)/",
            "app-1.2 (2)/v.1/",
            "app-1.2 (2)/v.1/x",
            "app-1.2/",
            "v.1 (2)/",
            "v.1 (2)/x",
            "v.1/",
        ]
    );
}

#[cfg(unix)]
#[test]
fn names_with_a_backslash_are_reported_not_stored() {
    for format in FORMATS {
        let t = tempdir().unwrap();
        let src = t.path().join("src");
        fs::create_dir_all(src.join("d\\ir")).unwrap();
        fs::write(src.join("d\\ir/inner"), "x").unwrap();
        fs::write(src.join("a\\b"), "x").unwrap();
        fs::write(src.join("good"), "x").unwrap();
        let archive = t.path().join(format!("a.{}", format.extension()));
        let made = create(vec![src], archive.clone(), format, Level::Fast);
        assert_eq!(made.error_count(), 2, "{format:?} {made:?}");
        assert_eq!(list(&archive.join("src")).unwrap().listing.len(), 1);
    }
}

#[test]
fn a_very_long_archive_name_can_be_created() {
    let t = tempdir().unwrap();
    let src = source_tree(t.path());
    let archive = t.path().join(format!("{}.zip", "n".repeat(250)));
    let made = create(vec![src], archive.clone(), ArchiveFormat::Zip, Level::Fast);
    assert_eq!(messages(&made), "");
    assert!(archive.exists());
}

#[test]
fn the_default_limits_accept_files_full_of_zeros() {
    let zeros = vec![0u8; 8 << 20];
    for format in FORMATS {
        let f = Fixture::new(format, &build(format, &[("zeros", &zeros)]));
        assert_eq!(messages(&f.extract()), "", "{format:?}");
    }
}

#[test]
fn a_sparse_file_cannot_dodge_the_ratio_limit() {
    let f = Fixture::new(ArchiveFormat::Tar, &sparse_tar(4 << 20));
    let request = ExtractRequest {
        limits: ArchiveLimits {
            ratio_floor: 1 << 20,
            ..ArchiveLimits::default()
        },
        ..f.request()
    };
    let done = extract(request, || {}).join();
    assert!(messages(&done).contains("max_ratio"), "{done:?}");
    assert!(tree(&f.out).is_empty());
}

#[test]
fn listing_stops_at_the_limits() {
    let zeros = vec![0u8; 4 << 20];
    let defaults = ArchiveLimits::default();
    let cases = [
        (
            ArchiveLimits {
                max_entries: 1,
                ..defaults
            },
            "max_entries",
        ),
        (
            ArchiveLimits {
                max_total_bytes: 1 << 20,
                ..defaults
            },
            "max_total_gib",
        ),
        (
            ArchiveLimits {
                max_ratio: 10,
                ratio_floor: 1 << 20,
                ..defaults
            },
            "max_ratio",
        ),
    ];
    for format in [ArchiveFormat::TarGz, ArchiveFormat::TarZst] {
        for (archive_limits, name) in cases {
            let f = Fixture::new(format, &build(format, &[("a", &zeros), ("b", b"b")]));
            let options = ListOptions {
                archive_limits,
                ..ListOptions::default()
            };
            let error = list_dir(&f.archive, &options).unwrap_err().to_string();
            assert!(error.contains(name), "{format:?}: {error}");
        }
    }
    // A cached index is held to the current limit too.
    let f = Fixture::new(ArchiveFormat::Zip, &zip_bytes(&[("a", b""), ("b", b"")]));
    assert!(list(&f.archive).is_ok());
    let options = ListOptions {
        archive_limits: ArchiveLimits {
            max_entries: 1,
            ..defaults
        },
        ..ListOptions::default()
    };
    assert!(list_dir(&f.archive, &options).is_err());
}
