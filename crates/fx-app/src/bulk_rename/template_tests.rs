use super::test_support::*;
use super::{ApplyError, ChainErrorKind, CompiledChain, InsertAt, Meta, MetaNeeds, Rule, Stamp};

fn insert_end(text: &str) -> Rule {
    Rule::Insert {
        text: text.to_owned(),
        at: InsertAt::End,
    }
}

fn expand(text: &str, counter: u64, meta: Option<&Meta>) -> Result<String, ApplyError> {
    let rules = vec![insert_end(text)];
    apply_item(rules, &file("/d/a"), counter, meta)
}

fn stamp() -> Stamp {
    Stamp {
        year: 2024,
        month: 3,
        day: 9,
        hour: 7,
        minute: 5,
        second: 2,
    }
}

fn meta() -> Meta {
    Meta {
        modified: Some(stamp()),
        created: Some(Stamp {
            year: 1999,
            ..stamp()
        }),
        exif_date: Some(Stamp {
            hour: 23,
            ..stamp()
        }),
        camera: Some("Cam".to_owned()),
        artist: Some("Art".to_owned()),
        album: Some("Alb".to_owned()),
        title: Some("Tit".to_owned()),
        track: Some(3),
        year: Some(2001),
    }
}

fn missing(token: &str) -> ApplyError {
    ApplyError::MissingToken(token.to_owned())
}

#[test]
fn name_ext_and_parent_come_from_the_item() {
    let item = file("/x/dir/photo.jpg");
    let rules = vec![insert_end("{name}|{ext}|{parent}")];
    assert_eq!(
        apply_item(rules, &item, 0, None).unwrap(),
        "photophoto|jpg|dir.jpg"
    );
}

#[test]
fn a_folder_has_no_ext_and_its_whole_name() {
    let rules = vec![insert_end("{name}-{ext}")];
    let out = apply_item(rules, &dir("/x/a.b"), 0, None).unwrap();
    assert_eq!(out, "a.ba.b-");
}

#[test]
fn n_is_one_based_and_can_be_zero_padded() {
    assert_eq!(expand("{n}", 0, None).unwrap(), "a1");
    assert_eq!(expand("{n:000}", 6, None).unwrap(), "a007");
    assert_eq!(expand("{n:00}", 1234, None).unwrap(), "a1235");
}

#[test]
fn braces_can_be_escaped() {
    assert_eq!(expand("{{x}}", 0, None).unwrap(), "a{x}");
}

#[test]
fn dates_default_to_iso_and_take_a_format() {
    let meta = meta();
    let at = |text| expand(text, 0, Some(&meta)).unwrap();
    assert_eq!(at("{modified}"), "a2024-03-09");
    assert_eq!(at("{modified:YYYYMMDD_HHmmss}"), "a20240309_070502");
    assert_eq!(at("{modified:DD.MM.YYYY}"), "a09.03.2024");
    assert_eq!(at("{created}"), "a1999-03-09");
    assert_eq!(at("{exif.date:HH-mm}"), "a23-05");
}

#[test]
fn tag_tokens_read_the_metadata() {
    let meta = meta();
    let out = expand(
        "{exif.camera}|{id3.artist}|{id3.album}|{id3.title}",
        0,
        Some(&meta),
    );
    assert_eq!(out.unwrap(), "aCam|Art|Alb|Tit");
    assert_eq!(
        expand("{id3.track:00}-{id3.year}", 0, Some(&meta)).unwrap(),
        "a03-2001"
    );
}

#[test]
fn a_token_without_a_value_reports_its_name() {
    let empty = Meta::default();
    assert_eq!(expand("{exif.date}", 0, None), Err(missing("exif.date")));
    assert_eq!(
        expand("{id3.artist}", 0, Some(&empty)),
        Err(missing("id3.artist"))
    );
    assert_eq!(
        expand("{id3.track}", 0, Some(&empty)),
        Err(missing("id3.track"))
    );
    assert_eq!(
        expand("{modified}", 0, Some(&empty)),
        Err(missing("modified"))
    );
}

#[test]
fn bad_formats_are_compile_errors() {
    for text in ["{n:ab}", "{n:}", "{name:x}", "{id3.track:1}"] {
        let err = CompiledChain::new(&chain(vec![insert_end(text)]))
            .err()
            .unwrap();
        assert!(
            matches!(err.kind, ChainErrorKind::Template(_)),
            "{text}: {err:?}"
        );
    }
}

fn needs(text: &str) -> MetaNeeds {
    compiled(vec![insert_end(text)]).needs()
}

#[test]
fn a_chain_needs_only_the_metadata_its_tokens_read() {
    assert!(!needs("{name}{n}").any());
    assert_eq!(
        needs("{modified}"),
        MetaNeeds {
            dates: true,
            ..MetaNeeds::default()
        }
    );
    assert_eq!(
        needs("{exif.date}"),
        MetaNeeds {
            exif: true,
            ..MetaNeeds::default()
        }
    );
    assert_eq!(
        needs("{exif.camera}"),
        MetaNeeds {
            exif: true,
            ..MetaNeeds::default()
        }
    );
    assert_eq!(
        needs("{id3.year}"),
        MetaNeeds {
            id3: true,
            ..MetaNeeds::default()
        }
    );
    let both = compiled(vec![rep("a", "{created}", ""), insert_end("{id3.title}")]);
    assert_eq!(
        both.needs(),
        MetaNeeds {
            dates: true,
            exif: false,
            id3: true
        }
    );
}

#[test]
fn disabled_steps_do_not_ask_for_metadata() {
    let mut chain = chain(vec![insert_end("{modified}")]);
    chain.steps[0].enabled = false;
    assert!(!CompiledChain::new(&chain).unwrap().needs().any());
}
