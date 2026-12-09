use super::super::boxes::shared_bit;
use super::super::model::{Check, Item, Tab, TabKind, Tri, as_text, mono, row};
use super::super::permissions;
use super::super::subject::{Subject, Types};
use super::super::totals::Totals;
use super::super::{details, general, multi};
use super::fixtures::*;
use crate::i18n::Language;
use crate::{t, tn, tr};
use fx_core::EntryKind;
use fx_core::meta::{Tally, Xattr, XdgDirs};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

#[test]
fn copied_text_aligns_values_and_skips_rows_without_text() {
    let tabs = [
        Tab {
            kind: TabKind::General,
            items: vec![
                Item::Heading("ignored".into()),
                Item::Name {
                    label: "Name".into(),
                    value: "a\nb".into(),
                },
                Item::Checks {
                    checks: vec![(
                        "box".into(),
                        Check {
                            bit: 1,
                            state: Tri::On,
                        },
                    )],
                    enabled: true,
                },
                Item::Note {
                    text: "note".into(),
                    error: false,
                },
            ],
        },
        Tab {
            kind: TabKind::Details,
            items: vec![mono("props.inode", "42"), row("Longer label", "x")],
        },
    ];
    assert_eq!(
        as_text("title", &tabs),
        "title\n\n[General]\nName          a b\n\n[Details]\nInode         42\nLonger label  x"
    );
}

#[test]
fn copied_text_of_nothing_is_the_title() {
    assert_eq!(as_text("title", &[]), "title");
}

#[test]
fn a_file_shows_identity_size_dates_and_volume() {
    let mut subject = subject("/home/a/build.sh", meta(EntryKind::File));
    subject.opens_with = Some("Editor".into());
    let items = general::items(&subject, &meta(EntryKind::File), Totals::default(), &[]);
    assert!(matches!(&items[0], Item::Name { value, .. } if value == "build.sh"));
    assert_eq!(value_of(&items, "prop.type").as_deref(), Some("Text"));
    assert_eq!(
        value_of(&items, "props.opens_with").as_deref(),
        Some("Editor")
    );
    assert_eq!(
        value_of(&items, "props.location").as_deref(),
        Some("/home/a")
    );
    assert_eq!(
        value_of(&items, "props.full_path").as_deref(),
        Some("/home/a/build.sh")
    );
    assert_eq!(
        value_of(&items, "prop.size").unwrap(),
        tn("prop.size_value", 2458, &[("size", "2.4 KB")])
    );
    assert_eq!(
        value_of(&items, "props.size_on_disk").as_deref(),
        Some("4.0 KB")
    );
    assert_eq!(value_of(&items, "props.contains"), None);
    assert_eq!(value_of(&items, "props.link_target"), None);
}

#[test]
fn dates_and_volume_are_listed_and_a_missing_date_is_a_dash() {
    let subject = subject("/home/a/build.sh", meta(EntryKind::File));
    let items = general::items(&subject, &meta(EntryKind::File), Totals::default(), &[]);
    assert_eq!(value_of(&items, "prop.created").as_deref(), Some("—"));
    assert_eq!(
        value_of(&items, "prop.modified").unwrap(),
        crate::format_time_seconds(meta(EntryKind::File).modified.unwrap())
    );
    assert_eq!(
        value_of(&items, "props.file_system").as_deref(),
        Some("ext4")
    );
    assert_eq!(
        value_of(&items, "props.free_space").unwrap(),
        tr("props.free_of", &[("free", "1.0 KB"), ("total", "2.0 KB")])
    );
}

#[test]
fn a_folder_counts_while_pending_and_then_settles() {
    let meta = meta(EntryKind::Dir);
    let subject = subject("/home/a/site", meta.clone());
    let pending = Totals {
        done: false,
        ..done(3, 1, 100)
    };
    let items = general::items(&subject, &meta, pending, &[]);
    let size = tn("prop.size_value", 100, &[("size", "100 B")]);
    assert_eq!(
        value_of(&items, "prop.size").unwrap(),
        tr("props.calculating_size", &[("size", &size)])
    );
    let contents = general::contents_text(3, 1);
    assert_eq!(
        value_of(&items, "props.contains").unwrap(),
        tr("props.calculating_items", &[("contents", &contents)])
    );
    assert_eq!(
        value_of(&items, "props.size_on_disk").unwrap(),
        tr("props.calculating_size", &[("size", "12.0 KB")])
    );
    let items = general::items(&subject, &meta, done(3, 1, 100), &[]);
    assert_eq!(value_of(&items, "prop.size"), Some(size));
    assert_eq!(value_of(&items, "props.contains"), Some(contents));
    assert!(notes(&items).is_empty());
}

#[test]
fn unreadable_entries_are_listed_with_their_reason_and_the_rest_counted() {
    let totals = Totals {
        unreadable: 3,
        ..done(0, 0, 0)
    };
    let failure = fx_core::meta::Failure {
        path: "/a/b/locked".into(),
        error: "Permission denied".into(),
    };
    let items = super::super::general::unreadable_items(totals, &[failure]);
    let rows = vec![("/a/b/locked".to_owned(), "Permission denied".to_owned())];
    assert!(items.contains(&Item::Failures { rows }));
    assert_eq!(
        notes(&items).last(),
        Some(&(tr("dialog.delete.more", &[("n", "2")]), false))
    );
}

#[test]
fn unreadable_content_is_reported_as_an_error() {
    let meta = meta(EntryKind::Dir);
    let totals = Totals {
        unreadable: 2,
        ..done(0, 0, 0)
    };
    let items = general::items(&subject("/a/b", meta.clone()), &meta, totals, &[]);
    assert_eq!(notes(&items), [(tn("props.unreadable", 2, &[]), true)]);
}

#[test]
fn contents_use_singular_and_plural_forms() {
    assert_eq!(general::contents_text(1, 2), "1 file, 2 folders");
    assert_eq!(general::contents_text(1200, 1), "1,200 files, 1 folder");
}

#[test]
fn unknown_facts_are_left_out() {
    let mut meta = meta(EntryKind::Symlink);
    meta.size_on_disk = None;
    meta.link_target = Some("/elsewhere".into());
    meta.volume.fs = None;
    meta.volume.space = None;
    let items = general::items(
        &subject("/a/l", meta.clone()),
        &meta,
        Totals::default(),
        &[],
    );
    assert_eq!(
        value_of(&items, "props.link_target").as_deref(),
        Some("/elsewhere")
    );
    assert_eq!(value_of(&items, "props.size_on_disk"), None);
    assert_eq!(value_of(&items, "props.opens_with"), None);
    assert!(!has_heading(&items, "props.volume"));
}

#[test]
fn a_root_cannot_be_renamed_and_has_no_location() {
    let meta = meta(EntryKind::Dir);
    let items = general::items(&subject("/", meta.clone()), &meta, done(0, 0, 0), &[]);
    assert!(!items.iter().any(|i| matches!(i, Item::Name { .. })));
    assert_eq!(value_of(&items, "prop.name").as_deref(), Some("/"));
    assert_eq!(value_of(&items, "props.location"), None);
}

#[test]
fn permissions_show_owner_matrix_and_bits() {
    let mut meta = meta(EntryKind::Dir);
    meta.unix = Some(unix(0o041_750));
    let items = permissions_of(&meta);
    assert_eq!(
        value_of(&items, "props.owner").as_deref(),
        Some("alex (1000)")
    );
    assert_eq!(value_of(&items, "props.group").as_deref(), Some("www (33)"));
    assert_eq!(value_of(&items, "props.octal").as_deref(), Some("1750"));
    assert_eq!(
        value_of(&items, "props.symbolic").as_deref(),
        Some("drwxr-x--T")
    );
    let (columns, cells) = matrix(&items);
    assert_eq!(columns[2], t("props.enter"));
    use Tri::{Off, On};
    assert_eq!(cells, [[On, On, On], [On, Off, On], [Off, Off, Off]]);
    assert_eq!(special(&items), [Off, Off, On]);
    assert!(!has_heading(&items, "props.acl"));
}

#[test]
fn files_offer_execute_and_unnamed_ids_stay_numbers() {
    let items = permissions_of(&meta(EntryKind::File));
    assert_eq!(matrix(&items).0[2], t("props.execute"));
    assert_eq!(permissions::account(None, 7), "7");
}

#[test]
fn shared_bits_are_mixed_only_when_modes_differ() {
    assert_eq!(shared_bit(&[4, 6], 4), Tri::On);
    assert_eq!(shared_bit(&[4, 6], 1), Tri::Off);
    assert_eq!(shared_bit(&[4, 6], 2), Tri::Mixed);
}

#[cfg(target_os = "linux")]
#[test]
fn acl_and_security_context_are_listed() {
    let mut meta = meta(EntryKind::File);
    meta.acl = vec![fx_core::meta::AclRow {
        who: "user:sam".into(),
        perms: "rw-".into(),
    }];
    let items = permissions_of(&meta);
    assert!(has_heading(&items, "props.acl"));
    assert_eq!(labelled(&items, "user:sam").as_deref(), Some("rw-"));
    assert_eq!(
        value_of(&items, "props.selinux").unwrap(),
        t("props.selinux_off")
    );
    meta.selinux = Some("system_u:object_r:etc_t".into());
    assert_eq!(
        value_of(&permissions_of(&meta), "props.selinux").as_deref(),
        Some("system_u:object_r:etc_t")
    );
}

#[test]
fn filesystems_without_permissions_explain_themselves() {
    let mut meta = meta(EntryKind::File);
    meta.volume.stores_permissions = false;
    meta.volume.fs = Some("vfat".into());
    let items = permissions_of(&meta);
    assert_eq!(
        notes(&items),
        [(tr("props.no_permissions", &[("fs", "vfat")]), false)]
    );
    assert_eq!(
        value_of(&items, "props.effective").as_deref(),
        Some("-rwxr-xr-x")
    );
    assert_eq!(
        value_of(&items, "props.mount_options").as_deref(),
        Some("rw,relatime")
    );
    assert_eq!(value_of(&items, "props.owner"), None);
    meta.volume.mount = None;
    assert_eq!(
        value_of(&permissions_of(&meta), "props.mount_options"),
        None
    );
}

#[test]
fn details_show_inode_device_and_attributes() {
    let mut meta = meta(EntryKind::File);
    meta.xattrs = vec![
        Xattr {
            name: "user.comment".into(),
            value: b"rc".to_vec(),
        },
        Xattr {
            name: "user.nul".into(),
            value: vec![0, 1],
        },
        Xattr {
            name: "user.bin".into(),
            value: vec![0xff],
        },
    ];
    let items = details::items(&meta);
    assert_eq!(value_of(&items, "props.inode").as_deref(), Some("42"));
    assert_eq!(
        value_of(&items, "props.device").as_deref(),
        Some("/dev/nvme0n1p2 (259:2)")
    );
    assert_eq!(value_of(&items, "props.hard_links").as_deref(), Some("2"));
    assert_eq!(
        value_of(&items, "props.block_size").as_deref(),
        Some("4096")
    );
    assert_eq!(value_of(&items, "props.mount_point").as_deref(), Some("/"));
    assert_eq!(labelled(&items, "user.comment").as_deref(), Some("rc"));
    assert_eq!(
        labelled(&items, "user.nul"),
        Some(tn("props.binary", 2, &[]))
    );
    assert_eq!(
        labelled(&items, "user.bin"),
        Some(tn("props.binary", 1, &[]))
    );
}

#[test]
fn details_leave_out_what_is_unknown() {
    let mut meta = meta(EntryKind::File);
    meta.volume.mount = None;
    let items = details::items(&meta);
    assert_eq!(value_of(&items, "props.device"), None);
    assert_eq!(value_of(&items, "props.mount_point"), None);
    assert!(!has_heading(&items, "props.xattrs"));
}

#[test]
fn without_unix_metadata_there_are_only_general_rows() {
    let mut meta = meta(EntryKind::File);
    meta.unix = None;
    assert!(permissions_of(&meta).is_empty() && details::items(&meta).is_empty());
    let built = built_tabs(&[subject("/a/b", meta)], &[Totals::default()], true);
    let kinds: Vec<TabKind> = built.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [TabKind::General]);
}

#[test]
fn one_entry_has_three_tabs_and_an_unreadable_one_only_a_reason() {
    let all = built_tabs(&[subject("/a/b", meta(EntryKind::File))], &[], true);
    let kinds: Vec<TabKind> = all.iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        [TabKind::General, TabKind::Permissions, TabKind::Details]
    );
    let gone = built_tabs(&[unreadable("/a/b")], &[], true);
    assert_eq!(gone.len(), 1);
    assert_eq!(
        notes(&gone[0].items),
        [(
            tr("props.cannot_read", &[("error", "Permission denied")]),
            true
        )]
    );
}

fn two_files_and_a_folder() -> (Vec<Subject>, Vec<Totals>) {
    let mut other = meta(EntryKind::File);
    other.modified = Some(std::time::UNIX_EPOCH);
    other.unix = Some(unix(0o100_644));
    let subjects = vec![
        subject("/p/a.txt", meta(EntryKind::File)),
        subject("/p/b.txt", other),
        subject("/p/site", meta(EntryKind::Dir)),
    ];
    let totals = vec![Totals::default(), Totals::default(), done(10, 2, 1000)];
    (subjects, totals)
}

#[test]
fn a_selection_is_summed_up() {
    let (subjects, totals) = two_files_and_a_folder();
    let items = multi::general(&subjects, &totals, true, &[], Vec::new());
    assert_eq!(
        value_of(&items, "props.selection").unwrap(),
        tn("props.items", 3, &[])
    );
    assert_eq!(
        value_of(&items, "props.contains").unwrap(),
        general::contents_text(2, 1)
    );
    assert_eq!(value_of(&items, "props.types").as_deref(), Some("Text (3)"));
    assert_eq!(value_of(&items, "props.location").as_deref(), Some("/p"));
    // Two files of 2458 bytes plus 1000 bytes in the folder; the folder's own length does not count.
    assert_eq!(
        value_of(&items, "props.total_size").unwrap(),
        general::size_text(2 * 2458 + 1000)
    );
    // Three entries of 4096 allocated bytes plus 8192 below the folder.
    assert_eq!(
        value_of(&items, "props.size_on_disk").as_deref(),
        Some("20.0 KB")
    );
    assert_eq!(
        value_of(&items, "props.including_folders").unwrap(),
        general::contents_text(12, 3)
    );
    assert_eq!(
        value_of(&items, "props.oldest").unwrap(),
        crate::format_time_seconds(std::time::UNIX_EPOCH)
    );
    assert_eq!(
        value_of(&items, "props.newest").unwrap(),
        crate::format_time_seconds(meta(EntryKind::File).modified.unwrap())
    );
    assert_eq!(
        value_of(&items, "props.file_system").as_deref(),
        Some("ext4")
    );
    assert_eq!(labelled(&items, "a.txt").as_deref(), Some("2.4 KB"));
    assert_eq!(labelled(&items, "site").as_deref(), Some("1000 B"));
    assert!(notes(&items).is_empty());
}

#[test]
fn a_selection_across_places_and_failures_says_so() {
    let mut elsewhere = meta(EntryKind::File);
    elsewhere.volume.fs = Some("vfat".into());
    elsewhere.size_on_disk = None;
    let mut one_type = subject("/q/c", elsewhere);
    one_type.type_text = "Image".into();
    let subjects = [
        subject("/p/a", meta(EntryKind::Dir)),
        one_type,
        unreadable("/p/locked"),
    ];
    let totals = [Totals::default(); 3];
    let items = multi::general(&subjects, &totals, false, &[], Vec::new());
    assert_eq!(
        value_of(&items, "props.location").unwrap(),
        t("props.mixed")
    );
    assert_eq!(
        value_of(&items, "props.types").as_deref(),
        Some("Text, Image, Other")
    );
    assert_eq!(value_of(&items, "props.size_on_disk"), None);
    assert!(!has_heading(&items, "props.volume"));
    assert_eq!(
        labelled(&items, "a").unwrap(),
        tr("props.calculating_size", &[("size", "0 B")])
    );
    assert_eq!(
        labelled(&items, "locked").as_deref(),
        Some("Permission denied")
    );
    let expected = tn(
        "props.cannot_read_many",
        1,
        &[("name", "locked"), ("error", "Permission denied")],
    );
    assert_eq!(notes(&items), [(expected, true)]);
}

#[test]
fn a_huge_selection_lists_only_the_first_items() {
    let subjects: Vec<Subject> = (0..103)
        .map(|n| subject(&format!("/p/{n}"), meta(EntryKind::File)))
        .collect();
    let items = multi::general(
        &subjects,
        &vec![Totals::default(); 103],
        true,
        &[],
        Vec::new(),
    );
    assert!(labelled(&items, "99").is_some());
    assert_eq!(labelled(&items, "100"), None);
    assert_eq!(
        notes(&items),
        [(tr("dialog.delete.more", &[("n", "3")]), false)]
    );
}

#[test]
fn differing_permissions_are_mixed() {
    let (subjects, _) = two_files_and_a_folder();
    let items = selection_permissions(&subjects);
    assert_eq!(
        value_of(&items, "props.owner").as_deref(),
        Some("alex (1000)")
    );
    assert_eq!(value_of(&items, "props.octal").unwrap(), "", "differs");
    assert_eq!(
        value_of(&items, "props.symbolic").unwrap(),
        t("props.mixed")
    );
    let cells = matrix(&items).1;
    assert_eq!((cells[1][2], cells[0][0]), (Tri::Mixed, Tri::On));
    let same = selection_permissions(&[subjects[0].clone(), subjects[2].clone()]);
    assert_eq!(
        value_of(&same, "props.symbolic").as_deref(),
        Some("rwxr-xr-x")
    );
}

#[test]
fn permissions_of_a_selection_need_every_entry_to_have_them() {
    let mut without = meta(EntryKind::File);
    without.unix = None;
    let mut fat = meta(EntryKind::File);
    fat.volume.stores_permissions = false;
    let with = subject("/p/a", meta(EntryKind::File));
    let both = [with.clone(), subject("/p/b", without)];
    assert!(selection_permissions(&both).is_empty());
    assert_eq!(built_tabs(&both, &[Totals::default(); 2], true).len(), 1);
    let both = [with, subject("/p/b", fat)];
    assert_eq!(
        selection_permissions(&both),
        [Item::Note {
            text: t("props.no_permissions_many").into(),
            error: false
        }]
    );
    assert!(selection_permissions(&[unreadable("/p/a")]).is_empty());
}

#[test]
fn totals_snapshot_the_tally_and_add_up() {
    let tally = Tally::default();
    for (counter, n) in [
        (&tally.files, 1),
        (&tally.dirs, 2),
        (&tally.bytes, 3),
        (&tally.on_disk, 4),
        (&tally.unreadable, 5),
    ] {
        counter.store(n, Relaxed);
    }
    let one = Totals::of(&tally, false);
    let expected = Totals {
        files: 1,
        dirs: 2,
        bytes: 3,
        on_disk: 4,
        unreadable: 5,
        done: false,
    };
    assert_eq!(one, expected);
    let sum = Totals::sum(&[one, one], true);
    assert_eq!(
        (
            sum.files,
            sum.dirs,
            sum.bytes,
            sum.on_disk,
            sum.unreadable,
            sum.done
        ),
        (2, 4, 6, 8, 10, true)
    );
    assert!(Totals::sum(&[], true).done);
    assert!(!Totals::sum(&[one], false).done);
}

fn type_database(root: &Path) -> Types {
    let put = |file: &str, text: &str| {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    put(
        "mime/globs2",
        "50:text/x-sh:*.sh\n50:text/x-bare:*.bare\n50:text/x-dir:*.d\n",
    );
    put(
        "mime/text/x-sh.xml",
        "<comment>Shell script</comment><comment xml:lang=\"zh_CN\">脚本</comment>",
    );
    put("applications/ed.desktop", "[Desktop Entry]\nName=Ed\n");
    put(
        "applications/mimeinfo.cache",
        "[MIME Cache]\ntext/x-sh=ed.desktop\ntext/x-dir=ed.desktop\n",
    );
    let dirs = XdgDirs {
        data: vec![root.to_path_buf()],
        config: Vec::new(),
    };
    Types::new(dirs, Language::En)
}

#[test]
fn types_come_from_the_database_with_fallbacks() {
    let root = tempfile::tempdir().unwrap();
    let mut types = type_database(root.path());
    let dir = tempfile::tempdir().unwrap();
    let mut of = |name: &str| {
        fs::write(dir.path().join(name), b"").unwrap();
        types.subject(&dir.path().join(name))
    };
    let script = of("a.sh");
    assert_eq!(script.type_text, "Shell script (text/x-sh)");
    assert_eq!(script.opens_with.as_deref(), Some("Ed"));
    assert_eq!(of("a.bare").type_text, "text/x-bare");
    assert_eq!(of("a.bare").opens_with, None);
    assert_eq!(of("a.rs").type_text, tr("kind.file_of", &[("ext", "RS")]));
    assert_eq!(of("README").type_text, t("kind.file"));
}

#[test]
fn folders_links_and_missing_entries_have_no_application() {
    let root = tempfile::tempdir().unwrap();
    let mut types = type_database(root.path());
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("x.d")).unwrap();
    let folder = types.subject(&dir.path().join("x.d"));
    assert_eq!(folder.type_text, t("kind.folder"));
    assert!(folder.is_dir() && folder.opens_with.is_none());
    assert_eq!(folder.name(), "x.d");
    let gone = types.subject(&dir.path().join("gone.sh"));
    assert_eq!(gone.meta.as_ref().unwrap_err(), t("os_error.not_found"));
    assert_eq!(gone.type_text, t("kind.misc"));
    assert!(!gone.is_dir() && gone.opens_with.is_none());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("x.d", dir.path().join("l.sh")).unwrap();
        let link = types.subject(&dir.path().join("l.sh"));
        assert_eq!(link.type_text, t("kind.symlink"));
        assert!(!link.is_dir() && link.opens_with.is_none());
    }
}

#[test]
fn descriptions_are_asked_for_in_the_ui_language() {
    let root = tempfile::tempdir().unwrap();
    type_database(root.path());
    let dirs = XdgDirs {
        data: vec![root.path().to_path_buf()],
        config: Vec::new(),
    };
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.sh"), b"").unwrap();
    let subject = Types::new(dirs, Language::Zh).subject(&dir.path().join("a.sh"));
    assert_eq!(subject.type_text, "脚本 (text/x-sh)");
}

#[test]
fn a_selection_of_folders_offers_enter_and_one_with_files_execute() {
    let column = |subjects: &[Subject]| matrix(&selection_permissions(subjects)).0[2].clone();
    let folder = subject("/p/d", meta(EntryKind::Dir));
    let file = subject("/p/f", meta(EntryKind::File));
    assert_eq!(column(&[folder.clone(), folder.clone()]), t("props.enter"));
    assert_eq!(column(&[folder, file]), t("props.execute"));
}

#[test]
fn the_permissions_tab_has_the_platform_name() {
    let key = if cfg!(windows) {
        "props.tab.security"
    } else {
        "props.tab.permissions"
    };
    assert_eq!(TabKind::Permissions.label(), t(key));
}
