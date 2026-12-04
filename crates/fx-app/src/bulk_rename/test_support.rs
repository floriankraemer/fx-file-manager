use super::{Chain, CompiledChain, Item, Meta, NumberMode, Rule, Step};
use std::path::PathBuf;

/// A Replace rule; `flags` holds r (regex), c (case sensitive), f (first only), e (include extension).
pub fn rep(find: &str, with: &str, flags: &str) -> Rule {
    Rule::Replace {
        find: find.to_owned(),
        replace: with.to_owned(),
        regex: flags.contains('r'),
        case_sensitive: flags.contains('c'),
        first_only: flags.contains('f'),
        include_ext: flags.contains('e'),
    }
}

pub fn number(mode: NumberMode, start: u64, step: u64, digits: u8, separator: &str) -> Rule {
    Rule::Number {
        mode,
        start,
        step,
        digits,
        separator: separator.to_owned(),
    }
}

pub fn file(path: &str) -> Item {
    Item {
        path: PathBuf::from(path),
        is_dir: false,
    }
}

pub fn dir(path: &str) -> Item {
    Item {
        path: PathBuf::from(path),
        is_dir: true,
    }
}

pub fn chain(rules: Vec<Rule>) -> Chain {
    Chain {
        steps: rules.into_iter().map(Step::new).collect(),
    }
}

pub fn compiled(rules: Vec<Rule>) -> CompiledChain {
    CompiledChain::new(&chain(rules)).unwrap()
}

pub fn apply_item(
    rules: Vec<Rule>,
    item: &Item,
    counter: u64,
    meta: Option<&Meta>,
) -> Result<String, super::ApplyError> {
    let mut out = String::new();
    compiled(rules).apply(item, counter, meta, &mut out)?;
    Ok(out)
}

/// The new name of the file `/d/<name>` as the first item of the counter order.
pub fn run(rules: Vec<Rule>, name: &str) -> String {
    run_at(rules, name, 0)
}

pub fn run_at(rules: Vec<Rule>, name: &str, counter: u64) -> String {
    apply_item(rules, &file(&format!("/d/{name}")), counter, None).unwrap()
}
