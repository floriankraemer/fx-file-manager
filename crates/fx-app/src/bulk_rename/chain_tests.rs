use super::test_support::*;
use super::{
    CaseMode, Chain, ChainError, ChainErrorKind, CompiledChain, ExtCase, InsertAt, NumberMode,
    Rule, Step, TemplateError,
};

fn insert(text: &str, at: InsertAt) -> Rule {
    Rule::Insert {
        text: text.to_owned(),
        at,
    }
}

fn case(mode: CaseMode, include_ext: bool) -> Rule {
    Rule::Case { mode, include_ext }
}

#[test]
fn names_and_folders_are_split_like_paths_do() {
    use super::rule::{file_name, parent_dir};
    use std::path::Path;
    for (path, name, dir) in [
        ("/d/a.txt", "a.txt", "/d"),
        ("/a", "a", "/"),
        ("a.txt", "a.txt", ""),
        ("/d/e/", "e", "/d"),
        ("/d//a", "a", "/d"),
    ] {
        assert_eq!(file_name(Path::new(path)), name, "{path}");
        assert_eq!(parent_dir(Path::new(path)), Path::new(dir), "{path}");
    }
}

fn compile_error(rules: Vec<Rule>) -> ChainError {
    CompiledChain::new(&chain(rules)).err().unwrap()
}

#[test]
fn plain_replace_ignores_case_by_default_and_keeps_the_extension() {
    assert_eq!(
        run(vec![rep("foo", "x", "")], "Foo foo FOO.txt"),
        "x x x.txt"
    );
    assert_eq!(run(vec![rep("txt", "md", "")], "txt.txt"), "md.txt");
}

#[test]
fn plain_replace_can_be_case_sensitive_or_first_only() {
    assert_eq!(
        run(vec![rep("foo", "x", "c")], "Foo foo FOO.txt"),
        "Foo x FOO.txt"
    );
    assert_eq!(
        run(vec![rep("foo", "x", "f")], "Foo foo FOO.txt"),
        "x foo FOO.txt"
    );
}

#[test]
fn replace_reaches_the_extension_only_when_asked() {
    assert_eq!(run(vec![rep("txt", "md", "e")], "txt.txt"), "md.md");
}

#[test]
fn plain_replace_matches_unicode_case_insensitively() {
    assert_eq!(run(vec![rep("ÄÖ", "ae", "")], "xäöy.txt"), "xaey.txt");
}

#[test]
fn plain_matches_do_not_overlap_and_may_follow_non_ascii_text() {
    assert_eq!(run(vec![rep("aa", "x", "")], "aaaa.txt"), "xx.txt");
    assert_eq!(run(vec![rep("AA", "x", "")], "aaa.txt"), "xa.txt");
    assert_eq!(run(vec![rep("e", "x", "")], "élan e.txt"), "élan x.txt");
    assert_eq!(run(vec![rep("long needle", "x", "")], "a.txt"), "a.txt");
}

#[test]
fn an_empty_find_changes_nothing() {
    assert_eq!(run(vec![rep("", "x", "")], "a.txt"), "a.txt");
}

#[test]
fn regex_replace_expands_capture_groups() {
    let swap = rep(r"(\d+)-(\d+)-(\d+)", "$3.$2.$1", "r");
    assert_eq!(
        run(vec![swap], "2023-05-17 photo.jpg"),
        "17.05.2023 photo.jpg"
    );
    assert_eq!(run(vec![rep("(a)", "${1}1", "r")], "a.txt"), "a1.txt");
    assert_eq!(run(vec![rep("a", "$0$0", "r")], "a.txt"), "aa.txt");
}

#[test]
fn dollar_dollar_is_a_literal_dollar_and_plain_replace_has_no_groups() {
    assert_eq!(run(vec![rep("a", "$$1", "r")], "a.txt"), "$1.txt");
    assert_eq!(run(vec![rep("a", "$1", "")], "a.txt"), "$1.txt");
}

#[test]
fn a_dollar_in_a_token_value_is_never_a_group() {
    let rules = vec![rep("(b)", "{name}", "r")];
    assert_eq!(run(rules, "price$1b.txt"), "price$1price$1b.txt");
}

#[test]
fn regex_first_only_stops_after_one_match() {
    assert_eq!(run(vec![rep(r"\d", "#", "rf")], "a1b2.txt"), "a#b2.txt");
}

#[test]
fn insert_goes_to_the_start_or_before_the_extension() {
    assert_eq!(
        run(vec![insert("pre_", InsertAt::Start)], "a.txt"),
        "pre_a.txt"
    );
    assert_eq!(
        run(vec![insert("_post", InsertAt::End)], "a.txt"),
        "a_post.txt"
    );
    assert_eq!(
        run(vec![insert("{parent}-", InsertAt::Start)], "a.txt"),
        "d-a.txt"
    );
}

#[test]
fn numbers_use_start_step_digits_and_separator() {
    let end = number(NumberMode::End, 10, 5, 4, "-");
    assert_eq!(run_at(vec![end], "a.txt", 2), "a-0020.txt");
    let start = number(NumberMode::Start, 10, 5, 4, "-");
    assert_eq!(run_at(vec![start], "a.txt", 2), "0020-a.txt");
    let replace = number(NumberMode::ReplaceName, 1, 1, 0, "");
    assert_eq!(run_at(vec![replace], "a.txt", 11), "12.txt");
}

#[test]
fn number_saturates_instead_of_overflowing() {
    let end = number(NumberMode::ReplaceName, u64::MAX, 2, 0, "");
    assert_eq!(run_at(vec![end], "a", 5), u64::MAX.to_string());
}

#[test]
fn case_modes_follow_unicode_rules() {
    assert_eq!(
        run(vec![case(CaseMode::Lower, false)], "ÄÖÜ.TXT"),
        "äöü.TXT"
    );
    assert_eq!(
        run(vec![case(CaseMode::Upper, false)], "straße.txt"),
        "STRASSE.txt"
    );
    assert_eq!(
        run(
            vec![case(CaseMode::Title, false)],
            "hello wORLD don't élan.txt"
        ),
        "Hello World Don't Élan.txt"
    );
    assert_eq!(
        run(vec![case(CaseMode::Sentence, false)], "hELLO wORLD.txt"),
        "Hello world.txt"
    );
}

#[test]
fn case_reaches_the_extension_only_when_asked() {
    assert_eq!(run(vec![case(CaseMode::Upper, true)], "a.txt"), "A.TXT");
}

#[test]
fn extension_case_changes_only_the_extension() {
    let upper = Rule::ExtensionCase {
        mode: ExtCase::Upper,
    };
    assert_eq!(run(vec![upper.clone()], "Mixed.txt"), "Mixed.TXT");
    assert_eq!(run(vec![upper], "Makefile"), "Makefile");
    let lower = Rule::ExtensionCase {
        mode: ExtCase::Lower,
    };
    assert_eq!(run(vec![lower], "A.JPG"), "A.jpg");
}

#[test]
fn folders_treat_the_whole_name_as_the_stem() {
    let item = dir("/d/photos.2023");
    let numbered = vec![number(NumberMode::End, 1, 1, 3, "_")];
    assert_eq!(
        apply_item(numbered, &item, 0, None).unwrap(),
        "photos.2023_001"
    );
    let upper = vec![case(CaseMode::Upper, false)];
    assert_eq!(apply_item(upper, &item, 0, None).unwrap(), "PHOTOS.2023");
    let ext = vec![Rule::ExtensionCase {
        mode: ExtCase::Upper,
    }];
    assert_eq!(apply_item(ext, &item, 0, None).unwrap(), "photos.2023");
}

#[test]
fn only_the_last_dot_starts_the_extension() {
    let numbered = vec![number(NumberMode::End, 1, 1, 3, "_")];
    assert_eq!(run(numbered, "photos.2023.txt"), "photos.2023_001.txt");
}

#[test]
fn steps_run_top_to_bottom() {
    let forward = vec![rep("a", "b", ""), rep("b", "c", "")];
    assert_eq!(run(forward, "a.txt"), "c.txt");
    let backward = vec![rep("b", "c", ""), rep("a", "b", "")];
    assert_eq!(run(backward, "a.txt"), "b.txt");
}

#[test]
fn disabled_steps_are_skipped_and_not_validated() {
    let chain = Chain {
        steps: vec![
            Step {
                rule: rep("(", "", "r"),
                enabled: false,
            },
            Step::new(rep("a", "b", "")),
        ],
    };
    let compiled = CompiledChain::new(&chain).unwrap();
    let mut out = String::new();
    compiled
        .apply(&file("/d/a.txt"), 0, None, &mut out)
        .unwrap();
    assert_eq!(out, "b.txt");
    assert!(!compiled.is_empty());
}

#[test]
fn a_chain_without_enabled_steps_is_empty() {
    let chain = Chain {
        steps: vec![Step {
            rule: rep("a", "b", ""),
            enabled: false,
        }],
    };
    assert!(CompiledChain::new(&chain).unwrap().is_empty());
}

#[test]
fn a_bad_regex_names_its_step() {
    let err = compile_error(vec![rep("a", "b", ""), rep("(", "", "r")]);
    assert_eq!(err.step, 1);
    assert!(matches!(err.kind, ChainErrorKind::Regex(_)));
}

#[test]
fn step_numbers_count_disabled_steps() {
    let chain = Chain {
        steps: vec![
            Step {
                rule: rep("a", "b", ""),
                enabled: false,
            },
            Step::new(rep("(", "", "r")),
        ],
    };
    assert_eq!(CompiledChain::new(&chain).err().unwrap().step, 1);
}

#[test]
fn template_errors_are_compile_errors() {
    let kind = |rules| compile_error(rules).kind;
    assert_eq!(
        kind(vec![rep("a", "{nope}", "")]),
        ChainErrorKind::Template(TemplateError::UnknownToken("nope".to_owned()))
    );
    assert_eq!(
        kind(vec![insert("{name", InsertAt::End)]),
        ChainErrorKind::Template(TemplateError::Unclosed)
    );
    assert_eq!(
        kind(vec![rep("a", "x}", "")]),
        ChainErrorKind::Template(TemplateError::Stray)
    );
}

#[test]
fn a_missing_capture_group_is_a_compile_error() {
    assert_eq!(
        compile_error(vec![rep("(a)", "$2", "r")]).kind,
        ChainErrorKind::Group(2)
    );
    assert_eq!(
        compile_error(vec![rep("(a)", "${3}", "r")]).kind,
        ChainErrorKind::Group(3)
    );
}

#[test]
fn freshly_added_rules_only_change_what_their_menu_entry_says() {
    let results = Rule::defaults().map(|rule| run(vec![rule], "Ab.TXT"));
    assert_eq!(
        results,
        ["Ab.TXT", "Ab.TXT", "Ab_001.TXT", "ab.TXT", "Ab.txt"]
    );
}

#[test]
fn a_saved_step_without_a_flag_is_enabled() {
    let saved = "[[steps]]\nrule = { type = \"extension_case\", mode = \"upper\" }\n";
    let chain: Chain = toml::from_str(saved).unwrap();
    assert_eq!(
        chain.steps,
        [Step::new(Rule::ExtensionCase {
            mode: ExtCase::Upper
        })]
    );
}

#[test]
fn paths_without_a_final_component_have_no_name() {
    use super::rule::{file_name, parent_dir};
    use std::path::Path;
    assert_eq!(file_name(Path::new("/")), "");
    assert_eq!(file_name(Path::new("/d/..")), "");
    assert_eq!(parent_dir(Path::new("/")), Path::new(""));
}
