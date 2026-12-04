use super::test_support::*;
use super::{
    InsertAt, Item, Meta, MetaCache, NumberMode, Order, Plan, PlanOptions, Rule, Stamp, Status,
};
use crate::ops::NameError;
use std::cell::Cell;
use std::path::{Path, PathBuf};

fn items(paths: &[&str]) -> Vec<Item> {
    paths.iter().map(|p| file(p)).collect()
}

fn plan_with(
    items: &[Item],
    rules: Vec<Rule>,
    opts: &PlanOptions,
    meta: &MetaCache,
    exists: impl Fn(&Path) -> bool,
) -> Plan {
    super::plan(items, &compiled(rules), opts, meta, exists)
}

fn plan_of(paths: &[&str], rules: Vec<Rule>) -> Plan {
    let opts = PlanOptions::default();
    plan_with(&items(paths), rules, &opts, &MetaCache::new(), |_| false)
}

fn statuses(plan: &Plan) -> Vec<Status> {
    plan.items.iter().map(|i| i.status.clone()).collect()
}

fn names(plan: &Plan) -> Vec<&str> {
    plan.items.iter().map(|i| i.to_name.as_str()).collect()
}

fn renumber(start: u64) -> Rule {
    number(NumberMode::ReplaceName, start, 1, 3, "")
}

#[test]
fn untouched_names_are_unchanged() {
    let plan = plan_of(&["/d/a.txt"], vec![rep("x", "y", "")]);
    assert_eq!(statuses(&plan), [Status::Unchanged]);
    assert_eq!(names(&plan), ["a.txt"]);
    assert!(!plan.ready());
}

#[test]
fn renamed_names_are_ok() {
    let plan = plan_of(&["/d/a.txt", "/d/b.txt"], vec![rep("a", "z", "")]);
    assert_eq!(statuses(&plan), [Status::Ok, Status::Unchanged]);
    assert_eq!(names(&plan), ["z.txt", "b.txt"]);
    assert!(plan.ready());
}

#[test]
fn skipped_items_keep_their_name_and_do_not_advance_the_counter() {
    let paths = ["/d/a.txt", "/d/b.txt", "/d/c.txt"];
    let mut opts = PlanOptions::default();
    opts.skipped.insert(PathBuf::from("/d/b.txt"));
    let plan = plan_with(
        &items(&paths),
        vec![renumber(1)],
        &opts,
        &MetaCache::new(),
        |_| false,
    );
    assert_eq!(statuses(&plan), [Status::Ok, Status::Skipped, Status::Ok]);
    assert_eq!(names(&plan), ["001.txt", "b.txt", "002.txt"]);
}

#[test]
fn a_skipped_problem_does_not_block_the_run() {
    let mut opts = PlanOptions::default();
    opts.skipped.insert(PathBuf::from("/d/b.txt"));
    let plan = plan_with(
        &items(&["/d/a.txt", "/d/b.txt"]),
        vec![rep("txt", "md", "e")],
        &opts,
        &MetaCache::new(),
        |_| false,
    );
    assert!(plan.ready());
    assert_eq!(plan.counts().problems, 0);
}

#[test]
fn items_wait_for_metadata_the_chain_reads() {
    let rules = || vec![rep("a", "{modified:YYYY}", "")];
    let paths = items(&["/d/a.txt"]);
    let opts = PlanOptions::default();
    let mut cache = MetaCache::new();
    let pending = plan_with(&paths, rules(), &opts, &cache, |_| false);
    assert_eq!(statuses(&pending), [Status::Pending]);
    assert_eq!(names(&pending), ["a.txt"]);
    assert!(!pending.ready());

    let stamp = Stamp {
        year: 2020,
        ..Stamp::default()
    };
    cache.insert(
        PathBuf::from("/d/a.txt"),
        Meta {
            modified: Some(stamp),
            ..Meta::default()
        },
    );
    let done = plan_with(&paths, rules(), &opts, &cache, |_| false);
    assert_eq!(names(&done), ["2020.txt"]);
}

#[test]
fn a_token_without_a_value_is_a_problem() {
    let mut cache = MetaCache::new();
    cache.insert(PathBuf::from("/d/a.txt"), Meta::default());
    let plan = plan_with(
        &items(&["/d/a.txt"]),
        vec![rep("a", "{exif.date}", "")],
        &PlanOptions::default(),
        &cache,
        |_| false,
    );
    assert_eq!(
        statuses(&plan),
        [Status::MissingToken("exif.date".to_owned())]
    );
    assert!(!plan.ready());
    assert_eq!(plan.counts().problems, 1);
}

#[test]
fn invalid_names_are_reported_with_the_reason() {
    let plan = plan_of(&["/d/a"], vec![rep("a", "", "")]);
    assert_eq!(statuses(&plan), [Status::Invalid(NameError::Empty)]);
    let plan = plan_of(&["/d/a.txt"], vec![rep("a", "x/y", "")]);
    assert_eq!(statuses(&plan), [Status::Invalid(NameError::Separator)]);
}

#[test]
fn equal_targets_are_duplicates_ignoring_case() {
    let plan = plan_of(&["/d/a1.txt", "/d/a2.txt"], vec![rep(r"\d", "", "r")]);
    assert_eq!(statuses(&plan), [Status::Duplicate, Status::Duplicate]);
    let plan = plan_of(
        &["/d/p.txt", "/d/q.txt"],
        vec![rep("p", "A", ""), rep("q", "a", "")],
    );
    assert_eq!(statuses(&plan), [Status::Duplicate, Status::Duplicate]);
    assert!(!plan.ready());
}

#[test]
fn a_target_that_equals_an_unchanged_item_is_a_duplicate() {
    let plan = plan_of(&["/d/A.txt", "/d/b.txt"], vec![rep("b", "a", "c")]);
    assert_eq!(statuses(&plan), [Status::Unchanged, Status::Duplicate]);
}

#[test]
fn the_parent_token_is_the_name_of_each_items_own_folder() {
    let insert = Rule::Insert {
        text: "{parent}-".to_owned(),
        at: InsertAt::Start,
    };
    let plan = plan_of(&["/x/d1/a.txt", "/x/d2/b.txt", "/x/d1/c.txt"], vec![insert]);
    assert_eq!(names(&plan), ["d1-a.txt", "d2-b.txt", "d1-c.txt"]);
}

#[test]
fn the_same_name_in_different_folders_is_fine() {
    let plan = plan_of(&["/d/a.txt", "/e/a.txt"], vec![rep("a", "z", "")]);
    assert_eq!(statuses(&plan), [Status::Ok, Status::Ok]);
}

#[test]
fn an_existing_target_is_reported() {
    let taken = |p: &Path| p == Path::new("/d/z.txt");
    let plan = plan_with(
        &items(&["/d/a.txt"]),
        vec![rep("a", "z", "")],
        &PlanOptions::default(),
        &MetaCache::new(),
        taken,
    );
    assert_eq!(statuses(&plan), [Status::Exists]);
    assert!(!plan.ready());
}

#[test]
fn a_swap_is_ok_and_asks_the_disk_nothing() {
    let asked = Cell::new(0);
    let plan = plan_with(
        &items(&["/d/2.txt", "/d/1.txt"]),
        vec![number(NumberMode::ReplaceName, 1, 1, 0, "")],
        &PlanOptions::default(),
        &MetaCache::new(),
        |_| {
            asked.set(asked.get() + 1);
            true
        },
    );
    assert_eq!(names(&plan), ["1.txt", "2.txt"]);
    assert_eq!(statuses(&plan), [Status::Ok, Status::Ok]);
    assert_eq!(asked.get(), 0);
}

#[test]
fn only_the_end_of_a_shift_chain_is_looked_up() {
    let asked = std::cell::RefCell::new(Vec::new());
    let plan = plan_with(
        &items(&["/d/001.txt", "/d/002.txt", "/d/003.txt"]),
        vec![renumber(2)],
        &PlanOptions::default(),
        &MetaCache::new(),
        |p| {
            asked.borrow_mut().push(p.to_path_buf());
            false
        },
    );
    assert!(plan.ready());
    assert_eq!(*asked.borrow(), [PathBuf::from("/d/004.txt")]);
}

#[test]
fn unchanged_items_are_never_looked_up() {
    let asked = Cell::new(0);
    let all = ["/d/a.txt", "/d/b.txt"];
    let plan = plan_with(
        &items(&all),
        vec![rep("x", "y", "")],
        &PlanOptions::default(),
        &MetaCache::new(),
        |_| {
            asked.set(asked.get() + 1);
            false
        },
    );
    assert_eq!(plan.counts().changed, 0);
    assert_eq!(asked.get(), 0);
}

#[test]
fn the_counter_can_restart_in_every_folder() {
    let paths = ["/d1/a.txt", "/d1/b.txt", "/d2/c.txt", "/d2/d.txt"];
    let run = |restart_per_folder| {
        let opts = PlanOptions {
            restart_per_folder,
            ..PlanOptions::default()
        };
        plan_with(
            &items(&paths),
            vec![renumber(1)],
            &opts,
            &MetaCache::new(),
            |_| false,
        )
    };
    assert_eq!(
        names(&run(false)),
        ["001.txt", "002.txt", "003.txt", "004.txt"]
    );
    assert_eq!(
        names(&run(true)),
        ["001.txt", "002.txt", "001.txt", "002.txt"]
    );
}

#[test]
fn name_order_counts_naturally_and_keeps_the_item_order() {
    let opts = PlanOptions {
        order: Order::Name,
        ..PlanOptions::default()
    };
    let paths = ["/d/b10.txt", "/d/b9.txt", "/d/a.txt"];
    let plan = plan_with(
        &items(&paths),
        vec![renumber(1)],
        &opts,
        &MetaCache::new(),
        |_| false,
    );
    assert_eq!(names(&plan), ["003.txt", "002.txt", "001.txt"]);
    assert_eq!(plan.items[0].from, PathBuf::from("/d/b10.txt"));
}

#[test]
fn date_order_prefers_the_exif_date_over_the_modified_date() {
    let at = |year| Stamp {
        year,
        ..Stamp::default()
    };
    let mut cache = MetaCache::new();
    for (name, modified, exif) in [
        ("x", 2020, None),
        ("y", 2021, Some(2019)),
        ("z", 2022, None),
    ] {
        let meta = Meta {
            modified: Some(at(modified)),
            exif_date: exif.map(at),
            ..Meta::default()
        };
        cache.insert(PathBuf::from(format!("/d/{name}.txt")), meta);
    }
    let opts = PlanOptions {
        order: Order::Date,
        ..PlanOptions::default()
    };
    let paths = ["/d/x.txt", "/d/y.txt", "/d/z.txt"];
    let plan = plan_with(&items(&paths), vec![renumber(1)], &opts, &cache, |_| false);
    assert_eq!(names(&plan), ["002.txt", "001.txt", "003.txt"]);
}

#[test]
fn counts_and_renames_cover_only_what_the_plan_says() {
    let mut opts = PlanOptions::default();
    opts.skipped.insert(PathBuf::from("/d/s.txt"));
    let paths = [
        "/d/a1.txt",
        "/d/a2.txt",
        "/d/keep.txt",
        "/d/s.txt",
        "/d/ok.txt",
    ];
    let rules = vec![
        rep(r"a\d", "a", "r"),
        rep("ok", "fine", ""),
        rep("s", "t", ""),
    ];
    let plan = plan_with(&items(&paths), rules, &opts, &MetaCache::new(), |_| false);
    assert_eq!(plan.counts().all, 5);
    assert_eq!(plan.counts().changed, 3);
    assert_eq!(plan.counts().problems, 2);
    assert!(!plan.ready());
    assert_eq!(
        plan.renames(),
        [(PathBuf::from("/d/ok.txt"), PathBuf::from("/d/fine.txt"))]
    );
}

#[test]
fn a_plan_with_nothing_to_rename_is_not_ready() {
    assert!(!Plan::default().ready());
}

#[test]
fn a_chain_that_does_not_compile_marks_every_ticked_item() {
    let mut opts = PlanOptions::default();
    opts.skipped.insert(PathBuf::from("/d/b.txt"));
    let plan = Plan::bad_pattern(&items(&["/d/a.txt", "/d/b.txt"]), &opts);
    assert_eq!(statuses(&plan), [Status::BadPattern, Status::Skipped]);
    assert_eq!(names(&plan), ["a.txt", "b.txt"]);
}
