use super::*;
use std::collections::BTreeMap;

fn pairs(list: &[(&str, &str)]) -> Vec<Pair> {
    list.iter()
        .map(|(from, to)| (PathBuf::from(from), PathBuf::from(to)))
        .collect()
}

fn free(_: &Path) -> bool {
    true
}

/// Runs the moves on a model of a case-insensitive disk: a step needs its source and a free target.
/// Returns where each original path ended up.
fn replay(start: &[&str], moves: &[Move]) -> BTreeMap<String, String> {
    let mut disk: BTreeMap<String, (String, String)> = start
        .iter()
        .map(|p| (p.to_lowercase(), ((*p).to_owned(), (*p).to_owned())))
        .collect();
    for step in moves {
        let (from, to) = (path_text(&step.from), path_text(&step.to));
        let (_, origin) = disk
            .remove(&from.to_lowercase())
            .unwrap_or_else(|| panic!("{from} is not there"));
        let clash = disk.insert(to.to_lowercase(), (to.clone(), origin));
        assert!(clash.is_none(), "{to} is taken");
        rebase_below(&mut disk, &from, &to);
    }
    disk.into_values().collect()
}

fn rebase_below(disk: &mut BTreeMap<String, (String, String)>, from: &str, to: &str) {
    let prefix = format!("{}/", from.to_lowercase());
    let moved: Vec<String> = disk
        .keys()
        .filter(|k| k.starts_with(&prefix))
        .cloned()
        .collect();
    for key in moved {
        let (path, origin) = disk.remove(&key).unwrap();
        let path = format!("{to}/{}", &path[prefix.len()..]);
        disk.insert(path.to_lowercase(), (path, origin));
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn expect(list: &[(&str, &str)]) -> BTreeMap<String, String> {
    list.iter()
        .map(|(at, origin)| ((*at).to_owned(), (*origin).to_owned()))
        .collect()
}

fn is_temp(path: &Path) -> bool {
    path.file_name()
        .unwrap()
        .to_string_lossy()
        .contains(".fxtmp-")
}

#[test]
fn independent_renames_take_one_step_each() {
    let moves = order(&pairs(&[("/r/a", "/r/b"), ("/r/x", "/r/y")]), free);
    assert_eq!(moves.len(), 2);
    let end = replay(&["/r/a", "/r/x"], &moves);
    assert_eq!(end, expect(&[("/r/b", "/r/a"), ("/r/y", "/r/x")]));
}

#[test]
fn a_shift_chain_runs_from_its_end_in_any_input_order() {
    let chain = [("/r/a", "/r/b"), ("/r/b", "/r/c"), ("/r/c", "/r/d")];
    for picks in [
        [0, 1, 2],
        [2, 1, 0],
        [1, 0, 2],
        [1, 2, 0],
        [0, 2, 1],
        [2, 0, 1],
    ] {
        let list: Vec<_> = picks.iter().map(|&i| chain[i]).collect();
        let moves = order(&pairs(&list), free);
        assert_eq!(moves.len(), 3, "{picks:?}");
        let end = replay(&["/r/a", "/r/b", "/r/c"], &moves);
        let want = expect(&[("/r/b", "/r/a"), ("/r/c", "/r/b"), ("/r/d", "/r/c")]);
        assert_eq!(end, want, "{picks:?}");
    }
}

#[test]
fn a_swap_goes_through_one_temp_name() {
    let moves = order(&pairs(&[("/r/a", "/r/b"), ("/r/b", "/r/a")]), free);
    assert_eq!(moves.len(), 3);
    assert!(is_temp(&moves[0].to) && is_temp(&moves[2].from));
    let end = replay(&["/r/a", "/r/b"], &moves);
    assert_eq!(end, expect(&[("/r/a", "/r/b"), ("/r/b", "/r/a")]));
}

#[test]
fn a_three_cycle_needs_one_temp_name() {
    let list = [("/r/a", "/r/b"), ("/r/b", "/r/c"), ("/r/c", "/r/a")];
    let moves = order(&pairs(&list), free);
    assert_eq!(moves.len(), 4);
    let end = replay(&["/r/a", "/r/b", "/r/c"], &moves);
    assert_eq!(
        end,
        expect(&[("/r/b", "/r/a"), ("/r/c", "/r/b"), ("/r/a", "/r/c")])
    );
}

#[test]
fn a_case_only_rename_is_never_a_single_step() {
    let moves = order(&pairs(&[("/r/a.txt", "/r/A.txt")]), free);
    assert_eq!(moves.len(), 2);
    assert!(is_temp(&moves[0].to));
    assert_eq!(
        replay(&["/r/a.txt"], &moves),
        expect(&[("/r/A.txt", "/r/a.txt")])
    );
}

#[test]
fn a_target_that_differs_in_case_from_a_source_waits_for_it() {
    let moves = order(&pairs(&[("/r/a", "/r/B"), ("/r/b", "/r/c")]), free);
    assert_eq!(moves.len(), 2);
    let end = replay(&["/r/a", "/r/b"], &moves);
    assert_eq!(end, expect(&[("/r/B", "/r/a"), ("/r/c", "/r/b")]));
}

#[test]
fn a_folder_is_renamed_after_everything_inside_it() {
    let list = [
        ("/r/d", "/r/e"),
        ("/r/d/f", "/r/d/g"),
        ("/r/d/s/x", "/r/d/s/y"),
    ];
    let moves = order(&pairs(&list), free);
    assert_eq!(moves.len(), 3);
    assert_eq!(moves[0].from, PathBuf::from("/r/d/s/x"));
    assert_eq!(moves[2].from, PathBuf::from("/r/d"));
    let end = replay(&["/r/d", "/r/d/f", "/r/d/s/x"], &moves);
    let want = expect(&[
        ("/r/e", "/r/d"),
        ("/r/e/g", "/r/d/f"),
        ("/r/e/s/y", "/r/d/s/x"),
    ]);
    assert_eq!(end, want);
}

#[test]
fn the_same_names_in_different_folders_do_not_depend_on_each_other() {
    let moves = order(&pairs(&[("/r/x/a", "/r/x/b"), ("/r/y/b", "/r/y/a")]), free);
    assert_eq!(moves.len(), 2);
    assert!(moves.iter().all(|m| !is_temp(&m.to)));
}

#[test]
fn renames_to_the_same_path_are_dropped() {
    assert!(order(&pairs(&[("/r/a", "/r/a")]), free).is_empty());
}

#[test]
fn temp_names_avoid_the_batch_and_taken_names() {
    let renames = pairs(&[("/r/a", "/r/b"), ("/r/b", "/r/a")]);
    let busy = |p: &Path| !p.to_string_lossy().ends_with("fxtmp-0");
    let moves = order(&renames, busy);
    assert!(moves[0].to.to_string_lossy().ends_with(".a.fxtmp-1"));

    let with_clash = pairs(&[
        ("/r/a", "/r/b"),
        ("/r/b", "/r/a"),
        ("/r/.a.fxtmp-0", "/r/z"),
    ]);
    let moves = order(&with_clash, free);
    let temp = moves.iter().find(|m| is_temp(&m.to)).unwrap();
    assert!(
        temp.to.to_string_lossy().ends_with(".a.fxtmp-1"),
        "{:?}",
        temp.to
    );
}
