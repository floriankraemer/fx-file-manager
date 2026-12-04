use super::*;
use crate::Settings;
use crate::bulk_rename::{CaseMode, InsertAt, Rule};

fn chain() -> Chain {
    Chain {
        steps: vec![
            Step::new(Rule::Insert {
                text: "pre_".to_owned(),
                at: InsertAt::Start,
            }),
            Step {
                rule: Rule::Case {
                    mode: CaseMode::Title,
                    include_ext: true,
                },
                enabled: false,
            },
            Step::new(Rule::Replace {
                find: r"(\d+)".to_owned(),
                replace: "$1-{n:000}".to_owned(),
                regex: true,
                case_sensitive: true,
                first_only: true,
                include_ext: false,
            }),
            Step::new(Rule::default_number()),
            Step::new(Rule::default_extension_case()),
        ],
    }
}

fn load(toml: &str) -> BulkRenameSettings {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, toml).unwrap();
    Settings::load_from(&path).bulk_rename
}

#[test]
fn presets_and_the_last_chain_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut settings = Settings::default();
    settings.bulk_rename.order = Order::Date;
    settings.bulk_rename.restart_per_folder = true;
    settings.bulk_rename.window = Some([800.0, 600.0]);
    settings.bulk_rename.last = chain();
    settings.bulk_rename.save_preset("Photos", &chain());
    settings.bulk_rename.save_preset("Empty", &Chain::default());
    settings.save_to(&path).unwrap();

    let loaded = Settings::load_from(&path).bulk_rename;
    assert_eq!(loaded, settings.bulk_rename);
    assert_eq!(loaded.preset("Photos").unwrap().chain(), chain());
}

#[test]
fn saving_under_an_existing_name_replaces_the_preset() {
    let mut settings = BulkRenameSettings::default();
    settings.save_preset("a", &Chain::default());
    settings.save_preset("a", &chain());
    assert_eq!(settings.presets.len(), 1);
    assert_eq!(settings.preset("a").unwrap().steps.len(), 5);
    settings.delete_preset("a");
    assert!(settings.preset("a").is_none());
}

#[test]
fn invalid_presets_are_dropped_and_the_rest_is_kept() {
    let loaded = load(
        r#"
[bulk_rename]
restart_per_folder = true

[[bulk_rename.presets]]
name = "Good"
[[bulk_rename.presets.steps]]
[bulk_rename.presets.steps.rule]
type = "insert"
text = "x"
at = "start"

[[bulk_rename.presets]]
name = "Broken"
[[bulk_rename.presets.steps]]
[bulk_rename.presets.steps.rule]
type = "nonsense"

[[bulk_rename.presets]]
name = "  "
steps = []
"#,
    );
    let names: Vec<_> = loaded.presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Good"]);
    assert!(loaded.presets[0].steps[0].enabled);
    assert!(loaded.restart_per_folder);
}

#[test]
fn an_invalid_last_chain_or_preset_list_falls_back_to_empty() {
    let loaded = load("[bulk_rename]\nlast = 5\npresets = \"oops\"\norder = \"name\"\n");
    assert_eq!(loaded.last, Chain::default());
    assert!(loaded.presets.is_empty());
    assert_eq!(loaded.order, Order::Name);
}
