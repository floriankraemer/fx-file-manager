//! A chain compiled once per change: regexes built, templates parsed. Applying it allocates nothing per item
//! beyond the caller's buffers.

use super::{CaseMode, Chain, ExtCase, InsertAt, NumberMode, Rule, file_name};
use crate::bulk_rename::template::{ApplyError, Ctx, Template, TemplateError, union};
use crate::bulk_rename::{Item, Meta, MetaNeeds};
use crate::format::extension;
use crate::tr;
use regex::{Captures, Regex, RegexBuilder};
use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChainErrorKind {
    Regex(String),
    Template(TemplateError),
    Group(usize),
}

/// A rule that cannot be compiled; `step` is its index in the chain, counting disabled steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainError {
    pub step: usize,
    pub kind: ChainErrorKind,
}

impl fmt::Display for ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let detail = match &self.kind {
            ChainErrorKind::Regex(msg) => tr("bulk_rename.error.regex", &[("detail", msg)]),
            ChainErrorKind::Template(err) => err.to_string(),
            ChainErrorKind::Group(n) => tr("bulk_rename.error.group", &[("n", &n.to_string())]),
        };
        let n = (self.step + 1).to_string();
        f.write_str(&tr(
            "bulk_rename.error.step",
            &[("n", &n), ("detail", &detail)],
        ))
    }
}

impl From<TemplateError> for ChainErrorKind {
    fn from(err: TemplateError) -> Self {
        Self::Template(err)
    }
}

enum Matcher {
    Nothing,
    Literal(String),
    /// Lowercase ASCII needle, matched case-insensitively without the regex engine.
    AsciiFold(Vec<u8>),
    Regex(Regex),
}

struct Replace {
    matcher: Matcher,
    with: Template,
    first_only: bool,
    include_ext: bool,
}

enum Compiled {
    Replace(Replace),
    Insert {
        text: Template,
        at: InsertAt,
    },
    Number {
        mode: NumberMode,
        start: u64,
        step: u64,
        digits: usize,
        separator: String,
    },
    Case {
        mode: CaseMode,
        include_ext: bool,
    },
    ExtensionCase(ExtCase),
}

pub struct CompiledChain {
    steps: Vec<Compiled>,
    needs: MetaNeeds,
}

impl CompiledChain {
    /// Disabled steps are skipped and not validated.
    pub fn new(chain: &Chain) -> Result<Self, ChainError> {
        let mut steps = Vec::new();
        let mut needs = MetaNeeds::default();
        for (index, step) in chain.steps.iter().enumerate().filter(|(_, s)| s.enabled) {
            let compiled =
                Compiled::new(&step.rule).map_err(|kind| ChainError { step: index, kind })?;
            needs = union(needs, compiled.needs());
            steps.push(compiled);
        }
        Ok(Self { steps, needs })
    }

    pub fn needs(&self) -> MetaNeeds {
        self.needs
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Writes the new name into `out`. Allocates a scratch buffer; hot loops use [`Self::apply_with`].
    pub fn apply(
        &self,
        item: &Item,
        counter: u64,
        meta: Option<&Meta>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        self.apply_with(item, counter, meta, out, &mut String::new())
    }

    /// Like [`Self::apply`] with a caller-owned scratch buffer. `counter` is the item's 0-based index in the counter order.
    pub fn apply_with(
        &self,
        item: &Item,
        counter: u64,
        meta: Option<&Meta>,
        out: &mut String,
        scratch: &mut String,
    ) -> Result<(), ApplyError> {
        let name = file_name(&item.path);
        let parent = item.path.parent().map_or(Cow::Borrowed(""), file_name);
        let subject = Subject {
            name: &name,
            parent: &parent,
            is_dir: item.is_dir,
        };
        self.apply_to(&subject, counter, meta, out, scratch)
    }

    /// Like [`Self::apply_with`] for a caller that already holds the names, so a folder's items share
    /// one parent name and no path is parsed per item.
    pub(crate) fn apply_to(
        &self,
        subject: &Subject<'_>,
        counter: u64,
        meta: Option<&Meta>,
        out: &mut String,
        scratch: &mut String,
    ) -> Result<(), ApplyError> {
        let name = subject.name;
        let (stem, ext) = if subject.is_dir {
            (name, "")
        } else {
            split_stem(name)
        };
        let ctx = Ctx {
            name: stem,
            ext: ext.strip_prefix('.').unwrap_or(ext),
            parent: subject.parent,
            is_dir: subject.is_dir,
            counter,
            meta,
        };
        out.clear();
        out.push_str(name);
        self.steps
            .iter()
            .try_for_each(|step| step.run(&ctx, out, scratch))
    }
}

/// An item as the chain sees it: its file name, its folder's name and whether it is a folder.
pub(crate) struct Subject<'a> {
    pub name: &'a str,
    pub parent: &'a str,
    pub is_dir: bool,
}

/// The name without its extension and the extension with its dot.
fn split_stem(name: &str) -> (&str, &str) {
    let ext = extension(name).len();
    if ext == 0 {
        return (name, "");
    }
    name.split_at(name.len() - ext - 1)
}

fn short_regex_error(err: &regex::Error) -> String {
    let text = err.to_string();
    let last = text.lines().last().unwrap_or(&text);
    last.trim_start_matches("error: ").to_owned()
}

impl Matcher {
    fn new(find: &str, regex: bool, case_sensitive: bool) -> Result<Self, ChainErrorKind> {
        if find.is_empty() {
            return Ok(Self::Nothing);
        }
        if !regex && case_sensitive {
            return Ok(Self::Literal(find.to_owned()));
        }
        if !regex && find.is_ascii() {
            return Ok(Self::AsciiFold(find.to_ascii_lowercase().into_bytes()));
        }
        let pattern = if regex {
            Cow::Borrowed(find)
        } else {
            Cow::Owned(regex::escape(find))
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!case_sensitive)
            .build()
            .map(Self::Regex)
            .map_err(|err| ChainErrorKind::Regex(short_regex_error(&err)))
    }
}

impl Replace {
    fn compile(
        find: &str,
        replace: &str,
        regex: bool,
        case_sensitive: bool,
    ) -> Result<(Matcher, Template), ChainErrorKind> {
        let matcher = Matcher::new(find, regex, case_sensitive)?;
        let with = Template::parse(replace, regex)?;
        let groups = match &matcher {
            Matcher::Regex(re) if regex => re.captures_len(),
            _ => usize::MAX,
        };
        match with.max_group() {
            Some(n) if n >= groups => Err(ChainErrorKind::Group(n)),
            _ => Ok((matcher, with)),
        }
    }

    fn run(&self, ctx: &Ctx<'_>, part: &str, out: &mut String) -> Result<(), ApplyError> {
        let mut splice = Splice { part, last: 0 };
        match &self.matcher {
            Matcher::Nothing => {}
            Matcher::Literal(find) => self.literal(&mut splice, find, ctx, out)?,
            Matcher::AsciiFold(needle) => self.ascii_fold(&mut splice, needle, ctx, out)?,
            Matcher::Regex(re) if self.with.uses_groups() => {
                self.captures(&mut splice, re, ctx, out)?;
            }
            Matcher::Regex(re) => self.matches(&mut splice, re, ctx, out)?,
        }
        out.push_str(&part[splice.last..]);
        Ok(())
    }

    fn literal(
        &self,
        splice: &mut Splice<'_>,
        find: &str,
        ctx: &Ctx<'_>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        for (start, found) in splice.part.match_indices(find) {
            splice.hit(&self.with, ctx, start..start + found.len(), None, out)?;
            if self.first_only {
                break;
            }
        }
        Ok(())
    }

    fn ascii_fold(
        &self,
        splice: &mut Splice<'_>,
        needle: &[u8],
        ctx: &Ctx<'_>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        let bytes = splice.part.as_bytes();
        let mut from = 0;
        while let Some(offset) = find_ascii_fold(&bytes[from..], needle) {
            let start = from + offset;
            from = start + needle.len();
            splice.hit(&self.with, ctx, start..from, None, out)?;
            if self.first_only {
                break;
            }
        }
        Ok(())
    }

    fn matches(
        &self,
        splice: &mut Splice<'_>,
        re: &Regex,
        ctx: &Ctx<'_>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        for found in re.find_iter(splice.part) {
            splice.hit(&self.with, ctx, found.range(), None, out)?;
            if self.first_only {
                break;
            }
        }
        Ok(())
    }

    fn captures(
        &self,
        splice: &mut Splice<'_>,
        re: &Regex,
        ctx: &Ctx<'_>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        for caps in re.captures_iter(splice.part) {
            let Some(whole) = caps.get(0) else { continue };
            splice.hit(&self.with, ctx, whole.range(), Some(&caps), out)?;
            if self.first_only {
                break;
            }
        }
        Ok(())
    }
}

/// Matches start and end on character boundaries because the needle is ASCII.
fn find_ascii_fold(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

/// Copies the text between matches and writes the replacement for each match.
struct Splice<'a> {
    part: &'a str,
    last: usize,
}

impl Splice<'_> {
    fn hit(
        &mut self,
        with: &Template,
        ctx: &Ctx<'_>,
        range: Range<usize>,
        caps: Option<&Captures<'_>>,
        out: &mut String,
    ) -> Result<(), ApplyError> {
        out.push_str(&self.part[self.last..range.start]);
        with.expand(ctx, caps, out)?;
        self.last = range.end;
        Ok(())
    }
}

impl Compiled {
    fn new(rule: &Rule) -> Result<Self, ChainErrorKind> {
        Ok(match rule {
            Rule::Replace {
                find,
                replace,
                regex,
                case_sensitive,
                first_only,
                include_ext,
            } => {
                let (matcher, with) = Replace::compile(find, replace, *regex, *case_sensitive)?;
                Self::Replace(Replace {
                    matcher,
                    with,
                    first_only: *first_only,
                    include_ext: *include_ext,
                })
            }
            Rule::Insert { text, at } => Self::Insert {
                text: Template::parse(text, false)?,
                at: *at,
            },
            Rule::Number {
                mode,
                start,
                step,
                digits,
                separator,
            } => Self::Number {
                mode: *mode,
                start: *start,
                step: *step,
                digits: usize::from(*digits),
                separator: separator.clone(),
            },
            Rule::Case { mode, include_ext } => Self::Case {
                mode: *mode,
                include_ext: *include_ext,
            },
            Rule::ExtensionCase { mode } => Self::ExtensionCase(*mode),
        })
    }

    fn needs(&self) -> MetaNeeds {
        match self {
            Self::Replace(r) => r.with.needs(),
            Self::Insert { text, .. } => text.needs(),
            _ => MetaNeeds::default(),
        }
    }

    fn include_ext(&self) -> bool {
        match self {
            Self::Replace(r) => r.include_ext,
            Self::Case { include_ext, .. } => *include_ext,
            _ => false,
        }
    }

    /// Rewrites `cur` through `next` and swaps them, so `cur` always holds the current name.
    fn run(&self, ctx: &Ctx<'_>, cur: &mut String, next: &mut String) -> Result<(), ApplyError> {
        let whole = ctx.is_dir || self.include_ext();
        let (stem, ext) = if whole {
            (cur.as_str(), "")
        } else {
            split_stem(cur)
        };
        next.clear();
        match self {
            Self::ExtensionCase(mode) => {
                next.push_str(stem);
                push_cased(CaseMode::from(*mode), ext, next);
            }
            _ => {
                self.transform(ctx, stem, next)?;
                next.push_str(ext);
            }
        }
        std::mem::swap(cur, next);
        Ok(())
    }

    fn transform(&self, ctx: &Ctx<'_>, part: &str, out: &mut String) -> Result<(), ApplyError> {
        match self {
            Self::Replace(r) => r.run(ctx, part, out)?,
            Self::Insert { text, at } => insert(text, *at, ctx, part, out)?,
            Self::Number { .. } => self.number(ctx, part, out),
            Self::Case { mode, .. } => push_cased(*mode, part, out),
            Self::ExtensionCase(_) => out.push_str(part),
        }
        Ok(())
    }

    fn number(&self, ctx: &Ctx<'_>, part: &str, out: &mut String) {
        let Self::Number {
            mode,
            start,
            step,
            digits,
            separator,
        } = self
        else {
            return;
        };
        let value = start.saturating_add(ctx.counter.saturating_mul(*step));
        let write_value = |out: &mut String| push_padded(out, value, *digits);
        match mode {
            NumberMode::Start => {
                write_value(out);
                out.push_str(separator);
                out.push_str(part);
            }
            NumberMode::End => {
                out.push_str(part);
                out.push_str(separator);
                write_value(out);
            }
            NumberMode::ReplaceName => write_value(out),
        }
    }
}

/// `value` in decimal, zero-padded to `width`; formatting machinery is far slower than this per item.
fn push_padded(out: &mut String, value: u64, width: usize) {
    let mut digits = [b'0'; 20];
    let mut at = digits.len();
    let mut rest = value;
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let used = digits.len() - at;
    out.extend(std::iter::repeat_n('0', width.saturating_sub(used)));
    out.extend(digits[at..].iter().map(|&d| char::from(d)));
}

fn insert(
    text: &Template,
    at: InsertAt,
    ctx: &Ctx<'_>,
    part: &str,
    out: &mut String,
) -> Result<(), ApplyError> {
    match at {
        InsertAt::Start => {
            text.expand(ctx, None, out)?;
            out.push_str(part);
        }
        InsertAt::End => {
            out.push_str(part);
            text.expand(ctx, None, out)?;
        }
    }
    Ok(())
}

impl From<ExtCase> for CaseMode {
    fn from(mode: ExtCase) -> Self {
        match mode {
            ExtCase::Lower => Self::Lower,
            ExtCase::Upper => Self::Upper,
        }
    }
}

fn push_cased(mode: CaseMode, text: &str, out: &mut String) {
    match mode {
        CaseMode::Lower => out.extend(text.chars().flat_map(char::to_lowercase)),
        CaseMode::Upper => out.extend(text.chars().flat_map(char::to_uppercase)),
        CaseMode::Title => push_title(text, out),
        CaseMode::Sentence => push_sentence(text, out),
    }
}

/// Words start after anything that is not a letter, digit or apostrophe, so "don't" stays one word.
fn push_title(text: &str, out: &mut String) {
    let mut word_start = true;
    for c in text.chars() {
        if !c.is_alphanumeric() {
            out.push(c);
            word_start = word_start || c != '\'';
            continue;
        }
        push_first_or_rest(c, word_start, out);
        word_start = false;
    }
}

fn push_sentence(text: &str, out: &mut String) {
    let mut first = true;
    for c in text.chars() {
        push_first_or_rest(c, first, out);
        first = first && !c.is_alphanumeric();
    }
}

fn push_first_or_rest(c: char, first: bool, out: &mut String) {
    if first {
        out.extend(c.to_uppercase());
        return;
    }
    out.extend(c.to_lowercase());
}
