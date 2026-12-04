//! Template text of a rule field: literal text, {token} placeholders and, for a regex Replace, $N capture references.

use super::{Meta, MetaNeeds, Stamp};
use crate::{t, tr};
use regex::Captures;
use std::fmt::{self, Write};

/// Insertable tokens for the picker: the text to insert and the i18n key of its description.
pub const TOKENS: &[(&str, &str)] = &[
    ("{name}", "bulk_rename.token.name"),
    ("{ext}", "bulk_rename.token.ext"),
    ("{parent}", "bulk_rename.token.parent"),
    ("{n}", "bulk_rename.token.n"),
    ("{modified}", "bulk_rename.token.modified"),
    ("{created}", "bulk_rename.token.created"),
    ("{exif.date}", "bulk_rename.token.exif_date"),
    ("{exif.camera}", "bulk_rename.token.exif_camera"),
    ("{id3.artist}", "bulk_rename.token.id3_artist"),
    ("{id3.album}", "bulk_rename.token.id3_album"),
    ("{id3.title}", "bulk_rename.token.id3_title"),
    ("{id3.track:00}", "bulk_rename.token.id3_track"),
    ("{id3.year}", "bulk_rename.token.id3_year"),
];

const DEFAULT_DATE_FORMAT: &str = "YYYY-MM-DD";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateError {
    UnknownToken(String),
    Unclosed,
    Stray,
    BadFormat { token: String, format: String },
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::UnknownToken(token) => tr("bulk_rename.error.unknown_token", &[("token", token)]),
            Self::Unclosed => t("bulk_rename.error.unclosed").to_owned(),
            Self::Stray => t("bulk_rename.error.stray").to_owned(),
            Self::BadFormat { token, format } => tr(
                "bulk_rename.error.format",
                &[("token", token), ("fmt", format)],
            ),
        };
        f.write_str(&text)
    }
}

/// A token has no value for this file; carries the token name, e.g. exif.date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyError {
    MissingToken(String),
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::MissingToken(token) = self;
        f.write_str(&tr("bulk_rename.status.missing_token", &[("token", token)]))
    }
}

/// Per-item values a template reads. Borrowed, so building one allocates nothing.
pub(super) struct Ctx<'a> {
    pub name: &'a str,
    pub ext: &'a str,
    pub parent: &'a str,
    pub is_dir: bool,
    pub counter: u64,
    pub meta: Option<&'a Meta>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Name,
    Ext,
    Parent,
    Camera,
    Artist,
    Album,
    Title,
}

impl Text {
    fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Ext => "ext",
            Self::Parent => "parent",
            Self::Camera => "exif.camera",
            Self::Artist => "id3.artist",
            Self::Album => "id3.album",
            Self::Title => "id3.title",
        }
    }

    fn value<'a>(self, ctx: &Ctx<'a>) -> Result<&'a str, ApplyError> {
        let from_meta = |get: fn(&Meta) -> Option<&str>| ctx.meta.and_then(get);
        let found = match self {
            Self::Name => Some(ctx.name),
            Self::Ext => Some(ctx.ext),
            Self::Parent => Some(ctx.parent),
            Self::Camera => from_meta(|m| m.camera.as_deref()),
            Self::Artist => from_meta(|m| m.artist.as_deref()),
            Self::Album => from_meta(|m| m.album.as_deref()),
            Self::Title => from_meta(|m| m.title.as_deref()),
        };
        found.ok_or_else(|| missing(self.key()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Num {
    Counter,
    Track,
    Year,
}

impl Num {
    fn key(self) -> &'static str {
        match self {
            Self::Counter => "n",
            Self::Track => "id3.track",
            Self::Year => "id3.year",
        }
    }

    fn value(self, ctx: &Ctx<'_>) -> Result<i64, ApplyError> {
        let found = match self {
            Self::Counter => i64::try_from(ctx.counter.saturating_add(1)).ok(),
            Self::Track => ctx.meta.and_then(|m| m.track).map(i64::from),
            Self::Year => ctx.meta.and_then(|m| m.year).map(i64::from),
        };
        found.ok_or_else(|| missing(self.key()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateSource {
    Modified,
    Created,
    Exif,
}

impl DateSource {
    fn key(self) -> &'static str {
        match self {
            Self::Modified => "modified",
            Self::Created => "created",
            Self::Exif => "exif.date",
        }
    }

    fn value(self, ctx: &Ctx<'_>) -> Result<Stamp, ApplyError> {
        let found = ctx.meta.and_then(|m| match self {
            Self::Modified => m.modified,
            Self::Created => m.created,
            Self::Exif => m.exif_date,
        });
        found.ok_or_else(|| missing(self.key()))
    }
}

fn missing(key: &str) -> ApplyError {
    ApplyError::MissingToken(key.to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DatePart {
    Lit(String),
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
}

const DATE_PARTS: [(&str, DatePart); 6] = [
    ("YYYY", DatePart::Year),
    ("MM", DatePart::Month),
    ("DD", DatePart::Day),
    ("HH", DatePart::Hour),
    ("mm", DatePart::Minute),
    ("ss", DatePart::Second),
];

fn parse_date_format(format: &str) -> Vec<DatePart> {
    let mut parts = Vec::new();
    let mut rest = format;
    while let Some(c) = rest.chars().next() {
        let known = DATE_PARTS.iter().find(|(name, _)| rest.starts_with(name));
        if let Some((name, part)) = known {
            parts.push(part.clone());
            rest = &rest[name.len()..];
            continue;
        }
        push_literal(&mut parts, c);
        rest = &rest[c.len_utf8()..];
    }
    parts
}

fn push_literal(parts: &mut Vec<DatePart>, c: char) {
    if let Some(DatePart::Lit(text)) = parts.last_mut() {
        text.push(c);
        return;
    }
    parts.push(DatePart::Lit(c.to_string()));
}

fn write_date(parts: &[DatePart], at: &Stamp, out: &mut String) {
    for part in parts {
        let _ = match part {
            DatePart::Lit(text) => out.write_str(text),
            DatePart::Year => write!(out, "{:04}", at.year),
            DatePart::Month => write!(out, "{:02}", at.month),
            DatePart::Day => write!(out, "{:02}", at.day),
            DatePart::Hour => write!(out, "{:02}", at.hour),
            DatePart::Minute => write!(out, "{:02}", at.minute),
            DatePart::Second => write!(out, "{:02}", at.second),
        };
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Lit(String),
    Group(usize),
    Text(Text),
    Num(Num, usize),
    Date(DateSource, Vec<DatePart>),
}

impl Piece {
    fn write(
        &self,
        ctx: &Ctx<'_>,
        caps: Option<&Captures<'_>>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        match self {
            Self::Lit(text) => out.push_str(text),
            Self::Group(n) => {
                let group = caps.and_then(|c| c.get(*n));
                out.push_str(group.map_or("", |m| m.as_str()));
            }
            Self::Text(text) => out.push_str(text.value(ctx)?),
            Self::Num(num, width) => {
                let _ = write!(out, "{:0width$}", num.value(ctx)?, width = *width);
            }
            Self::Date(source, parts) => write_date(parts, &source.value(ctx)?, out),
        }
        Ok(())
    }

    fn needs(&self) -> MetaNeeds {
        let mut needs = MetaNeeds::default();
        match self {
            Self::Date(DateSource::Exif, _) | Self::Text(Text::Camera) => needs.exif = true,
            Self::Date(..) => needs.dates = true,
            Self::Text(Text::Artist | Text::Album | Text::Title)
            | Self::Num(Num::Track | Num::Year, _) => needs.id3 = true,
            _ => {}
        }
        needs
    }
}

pub(super) fn union(a: MetaNeeds, b: MetaNeeds) -> MetaNeeds {
    MetaNeeds {
        dates: a.dates || b.dates,
        exif: a.exif || b.exif,
        id3: a.id3 || b.id3,
    }
}

/// Parsed once per chain change. Token values are written as they are and never re-read, so a '$' in a
/// value cannot turn into a capture reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Template {
    pieces: Vec<Piece>,
}

impl Template {
    /// With `groups`, '$N' and '${N}' reference regex capture groups and '$$' is a literal '$'.
    /// '{{' and '}}' are literal braces.
    pub(super) fn parse(src: &str, groups: bool) -> Result<Self, TemplateError> {
        let mut parser = Parser {
            rest: src,
            groups,
            pieces: Vec::new(),
            literal: String::new(),
        };
        while let Some(c) = parser.next() {
            parser.step(c)?;
        }
        parser.flush();
        Ok(Self {
            pieces: parser.pieces,
        })
    }

    pub(super) fn expand(
        &self,
        ctx: &Ctx<'_>,
        caps: Option<&Captures<'_>>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        self.pieces.iter().try_for_each(|p| p.write(ctx, caps, out))
    }

    pub(super) fn uses_groups(&self) -> bool {
        self.max_group().is_some()
    }

    pub(super) fn max_group(&self) -> Option<usize> {
        self.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Group(n) => Some(*n),
                _ => None,
            })
            .max()
    }

    pub(super) fn needs(&self) -> MetaNeeds {
        self.pieces
            .iter()
            .fold(MetaNeeds::default(), |acc, p| union(acc, p.needs()))
    }
}

struct Parser<'a> {
    rest: &'a str,
    groups: bool,
    pieces: Vec<Piece>,
    literal: String,
}

impl Parser<'_> {
    fn next(&mut self) -> Option<char> {
        let c = self.rest.chars().next()?;
        self.rest = &self.rest[c.len_utf8()..];
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.rest.starts_with(c);
        if found {
            self.rest = &self.rest[c.len_utf8()..];
        }
        found
    }

    fn flush(&mut self) {
        if !self.literal.is_empty() {
            self.pieces
                .push(Piece::Lit(std::mem::take(&mut self.literal)));
        }
    }

    fn push_piece(&mut self, piece: Piece) {
        self.flush();
        self.pieces.push(piece);
    }

    fn step(&mut self, c: char) -> Result<(), TemplateError> {
        match c {
            '{' => return self.open(),
            '}' if !self.eat('}') => return Err(TemplateError::Stray),
            '$' if self.groups => self.dollar(),
            _ => self.literal.push(c),
        }
        Ok(())
    }

    fn open(&mut self) -> Result<(), TemplateError> {
        if self.eat('{') {
            self.literal.push('{');
            return Ok(());
        }
        let end = self.rest.find('}').ok_or(TemplateError::Unclosed)?;
        let body = &self.rest[..end];
        self.rest = &self.rest[end + 1..];
        let piece = token_piece(body)?;
        self.push_piece(piece);
        Ok(())
    }

    fn dollar(&mut self) {
        if self.eat('$') {
            self.literal.push('$');
            return;
        }
        match self.group_reference() {
            Some(n) => self.push_piece(Piece::Group(n)),
            None => self.literal.push('$'),
        }
    }

    fn group_reference(&mut self) -> Option<usize> {
        if let Some(inner) = self.rest.strip_prefix('{') {
            let end = inner.find('}')?;
            let n = digits(&inner[..end])?;
            self.rest = &inner[end + 1..];
            return Some(n);
        }
        let len = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let n = digits(&self.rest[..len])?;
        self.rest = &self.rest[len..];
        Some(n)
    }
}

fn digits(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn token_piece(body: &str) -> Result<Piece, TemplateError> {
    let (key, format) = match body.split_once(':') {
        Some((key, format)) => (key, Some(format)),
        None => (body, None),
    };
    let text = |t| no_format(key, format).map(|()| Piece::Text(t));
    match key {
        "name" => text(Text::Name),
        "ext" => text(Text::Ext),
        "parent" => text(Text::Parent),
        "exif.camera" => text(Text::Camera),
        "id3.artist" => text(Text::Artist),
        "id3.album" => text(Text::Album),
        "id3.title" => text(Text::Title),
        "n" => number(key, format, Num::Counter),
        "id3.track" => number(key, format, Num::Track),
        "id3.year" => number(key, format, Num::Year),
        "modified" => Ok(date(format, DateSource::Modified)),
        "created" => Ok(date(format, DateSource::Created)),
        "exif.date" => Ok(date(format, DateSource::Exif)),
        _ => Err(TemplateError::UnknownToken(key.to_owned())),
    }
}

fn bad_format(token: &str, format: &str) -> TemplateError {
    TemplateError::BadFormat {
        token: token.to_owned(),
        format: format.to_owned(),
    }
}

fn no_format(key: &str, format: Option<&str>) -> Result<(), TemplateError> {
    match format {
        None => Ok(()),
        Some(f) => Err(bad_format(key, f)),
    }
}

fn number(key: &str, format: Option<&str>, num: Num) -> Result<Piece, TemplateError> {
    let width = match format {
        None => 0,
        Some(f) if !f.is_empty() && f.bytes().all(|b| b == b'0') => f.len(),
        Some(f) => return Err(bad_format(key, f)),
    };
    Ok(Piece::Num(num, width))
}

fn date(format: Option<&str>, source: DateSource) -> Piece {
    Piece::Date(
        source,
        parse_date_format(format.unwrap_or(DEFAULT_DATE_FORMAT)),
    )
}
