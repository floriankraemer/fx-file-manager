//! `{name}` markers in command arguments. Braces around anything but an identifier stay literal.

pub(crate) const KNOWN: [&str; 5] = ["path", "paths", "dir", "name", "stem"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Segment<'a> {
    Text(&'a str),
    Var(&'a str),
}

pub(crate) fn segments(mut text: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    while let Some((start, name)) = first_var(text) {
        if start > 0 {
            out.push(Segment::Text(&text[..start]));
        }
        out.push(Segment::Var(name));
        text = &text[start + name.len() + 2..];
    }
    if !text.is_empty() {
        out.push(Segment::Text(text));
    }
    out
}

/// The names of the placeholders in `text`.
pub(crate) fn vars(text: &str) -> impl Iterator<Item = &str> {
    segments(text).into_iter().filter_map(|s| match s {
        Segment::Var(name) => Some(name),
        Segment::Text(_) => None,
    })
}

fn first_var(text: &str) -> Option<(usize, &str)> {
    text.match_indices('{').find_map(|(start, _)| {
        let rest = &text[start + 1..];
        let name = &rest[..rest.find('}')?];
        is_identifier(name).then_some((start, name))
    })
}

fn is_identifier(name: &str) -> bool {
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    starts_well && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
