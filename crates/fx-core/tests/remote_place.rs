//! Name clashes of the remote copy engine that need a real folder tree; this machine stands in for a server.

use fx_core::{ConflictPolicy, Endpoint, Op, RemoteItem, RemoteRequest, Summary, Transfer};
use std::fs;
use std::path::Path;

fn copy(src: &Path, dst: &Path, policy: ConflictPolicy) -> Summary {
    let item = RemoteItem {
        src: Endpoint::local(src).unwrap(),
        dst: Endpoint::local(dst).unwrap(),
    };
    let request = RemoteRequest {
        items: vec![item],
        op: Op::Copy,
        policy,
        workers: 1,
    };
    Transfer::start_remote(request, || {}).join()
}

#[test]
fn a_file_in_the_way_of_a_folder_is_skipped_kept_or_reported() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::write(src.join("f"), "new").unwrap();
    fs::write(&dst, "old").unwrap();

    assert_eq!(copy(&src, &dst, ConflictPolicy::Skip).skipped, 1);
    assert_eq!(copy(&src, &dst, ConflictPolicy::Overwrite).error_count(), 1);
    assert_eq!(fs::read_to_string(&dst).unwrap(), "old");

    assert_eq!(copy(&src, &dst, ConflictPolicy::KeepBoth).error_count(), 0);
    let copied = t.path().join("dst (2)").join("f");
    assert_eq!(fs::read_to_string(copied).unwrap(), "new");
}

#[test]
fn a_folder_is_never_replaced_by_a_file() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::write(&src, "new").unwrap();
    fs::create_dir(&dst).unwrap();

    assert_eq!(copy(&src, &dst, ConflictPolicy::Overwrite).error_count(), 1);
    assert!(dst.is_dir());
}

#[test]
fn a_copy_onto_itself_is_numbered_even_under_overwrite() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("f");
    fs::write(&src, "data").unwrap();

    assert_eq!(copy(&src, &src, ConflictPolicy::Overwrite).error_count(), 0);
    assert_eq!(fs::read_dir(t.path()).unwrap().count(), 2);
}

#[test]
fn a_missing_destination_folder_is_an_error() {
    let t = tempfile::tempdir().unwrap();
    let (file, dir) = (t.path().join("f"), t.path().join("d"));
    fs::write(&file, "data").unwrap();
    fs::create_dir(&dir).unwrap();
    let missing = t.path().join("missing").join("x");

    assert_eq!(copy(&file, &missing, ConflictPolicy::Skip).error_count(), 1);
    assert_eq!(copy(&dir, &missing, ConflictPolicy::Skip).error_count(), 1);
}
