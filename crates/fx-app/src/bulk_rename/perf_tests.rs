use super::test_support::*;
use super::{MetaCache, NumberMode, PlanOptions, Rule, plan};
use std::time::{Duration, Instant};

const NAMES: usize = 10_000;
const RUNS: usize = 5;
const BUDGET: Duration = Duration::from_millis(10);

#[test]
fn planning_10000_names_stays_within_the_budget() {
    let items: Vec<_> = (0..NAMES)
        .map(|i| file(&format!("/d/IMG_{i:05} copy.JPG")))
        .collect();
    let chain = compiled(vec![
        rep("copy", "edit", ""),
        rep(r"_(\d+)", "-$1", "r"),
        Rule::Number {
            mode: NumberMode::End,
            start: 1,
            step: 1,
            digits: 5,
            separator: "_".to_owned(),
        },
    ]);
    let opts = PlanOptions::default();
    let meta = MetaCache::new();

    let (planned, took) = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let planned = plan(&items, &chain, &opts, &meta, |_| false);
            (planned, started.elapsed())
        })
        .min_by_key(|(_, took)| *took)
        .unwrap();

    println!("planned {NAMES} names in {took:?} (best of {RUNS})");
    assert_eq!(planned.items.len(), NAMES);
    assert!(planned.ready());
    if !cfg!(debug_assertions) {
        assert!(took < BUDGET, "planning took {took:?}, budget {BUDGET:?}");
    }
}
