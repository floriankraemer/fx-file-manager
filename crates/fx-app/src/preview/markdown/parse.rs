//! Folds pulldown-cmark's event stream into a [`Document`].

use super::document::{Alignment, Block, Document, Inline, ListItem, Span};
use pulldown_cmark::{Alignment as ColumnAlignment, Event, Options, Parser, Tag, TagEnd};
use std::mem::take;

/// Containers nested deeper than this are flattened into their parent, so that untrusted input cannot
/// overflow the stack of whoever walks the tree. A list level takes two: the list and its item.
const MAX_DEPTH: usize = 32;

pub(super) fn parse(text: &str) -> Document {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut builder = Builder::default();
    for event in Parser::new_ext(text, options) {
        builder.event(event);
    }
    builder.finish()
}

#[derive(Default)]
enum Kind {
    #[default]
    Root,
    Quote,
    List(Option<u64>),
    Item,
}

#[derive(Default)]
struct Frame {
    kind: Kind,
    blocks: Vec<Block>,
    items: Vec<ListItem>,
    task: Option<bool>,
}

#[derive(Default)]
struct Table {
    alignments: Vec<Alignment>,
    header: Vec<Vec<Inline>>,
    rows: Vec<Vec<Vec<Inline>>>,
    row: Vec<Vec<Inline>>,
}

#[derive(Default)]
struct Builder {
    root: Frame,
    stack: Vec<Frame>,
    /// For every container the input opened, whether it got a frame of its own.
    opened: Vec<bool>,
    inlines: Vec<Inline>,
    bold: usize,
    italic: usize,
    strike: usize,
    link: Option<String>,
    code: Option<String>,
    table: Table,
}

impl Builder {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Code(text) => self.span(&text, true),
            Event::Html(html) | Event::InlineHtml(html) => self.literal(&html),
            Event::SoftBreak => self.span(" ", false),
            Event::HardBreak => self.inlines.push(Inline::Break),
            Event::Rule => self.block(Block::Rule),
            Event::TaskListMarker(checked) => self.task(checked),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph | Tag::Heading { .. } | Tag::HtmlBlock => self.flush(),
            Tag::BlockQuote(_) => self.open(Kind::Quote),
            Tag::List(start) => self.open(Kind::List(start)),
            Tag::Item => self.open(Kind::Item),
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::Table(columns) => {
                self.flush();
                self.table.alignments = columns.into_iter().map(alignment).collect();
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => self.link = web_link(&dest_url),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.flush(),
            TagEnd::Heading(level) => {
                let inlines = take(&mut self.inlines);
                self.push(Block::Heading {
                    level: level as u8,
                    inlines,
                });
            }
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item => self.close(),
            TagEnd::CodeBlock => {
                let text = self.code.take().unwrap_or_default();
                self.push(Block::Code { text });
            }
            TagEnd::TableCell => self.table.row.push(take(&mut self.inlines)),
            TagEnd::TableHead => self.table.header = take(&mut self.table.row),
            TagEnd::TableRow => self.table.rows.push(take(&mut self.table.row)),
            TagEnd::Table => self.end_table(),
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => self.link = None,
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        match &mut self.code {
            Some(code) => code.push_str(text),
            None => self.span(text, false),
        }
    }

    /// Raw HTML is shown as written, line by line.
    fn literal(&mut self, html: &str) {
        for (index, line) in html.split('\n').enumerate() {
            if index > 0 {
                self.inlines.push(Inline::Break);
            }
            self.span(line, false);
        }
    }

    fn span(&mut self, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        let mut span = Span {
            text: String::new(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code,
            link: self.link.clone(),
        };
        if let Some(Inline::Text(last)) = self.inlines.last_mut()
            && same_style(last, &span)
        {
            last.text.push_str(text);
            return;
        }
        span.text = text.to_owned();
        self.inlines.push(Inline::Text(span));
    }

    fn frame(&mut self) -> &mut Frame {
        self.stack.last_mut().unwrap_or(&mut self.root)
    }

    fn push(&mut self, block: Block) {
        self.frame().blocks.push(block);
    }

    fn block(&mut self, block: Block) {
        self.flush();
        self.push(block);
    }

    /// Turns loose inline content, as in a tight list item, into a paragraph.
    fn flush(&mut self) {
        while matches!(self.inlines.last(), Some(Inline::Break)) {
            self.inlines.pop();
        }
        if self.inlines.is_empty() {
            return;
        }
        let inlines = take(&mut self.inlines);
        self.push(Block::Paragraph(inlines));
    }

    fn open(&mut self, kind: Kind) {
        self.flush();
        // An item always follows its list into the tree, or the list would lose its content.
        let in_list = matches!(kind, Kind::Item) && matches!(self.frame().kind, Kind::List(_));
        let fits = in_list || self.stack.len() < MAX_DEPTH;
        self.opened.push(fits);
        if fits {
            self.stack.push(Frame {
                kind,
                ..Frame::default()
            });
        }
    }

    fn close(&mut self) {
        self.flush();
        if self.opened.pop() != Some(true) {
            return;
        }
        let Some(frame) = self.stack.pop() else {
            return;
        };
        match frame.kind {
            Kind::Root => {}
            Kind::Quote => self.push(Block::Quote(frame.blocks)),
            Kind::List(start) => self.push(Block::List {
                start,
                items: frame.items,
            }),
            Kind::Item => self.frame().items.push(ListItem {
                task: frame.task,
                blocks: frame.blocks,
            }),
        }
    }

    fn task(&mut self, checked: bool) {
        if self.opened.last() == Some(&true) {
            self.frame().task = Some(checked);
        }
    }

    fn end_table(&mut self) {
        let table = take(&mut self.table);
        self.push(Block::Table {
            header: table.header,
            rows: table.rows,
            alignments: table.alignments,
        });
    }

    fn finish(mut self) -> Document {
        self.flush();
        Document {
            blocks: self.root.blocks,
        }
    }
}

fn same_style(a: &Span, b: &Span) -> bool {
    (a.bold, a.italic, a.strike, a.code, &a.link) == (b.bold, b.italic, b.strike, b.code, &b.link)
}

fn alignment(column: ColumnAlignment) -> Alignment {
    match column {
        ColumnAlignment::Center => Alignment::Center,
        ColumnAlignment::Right => Alignment::Right,
        ColumnAlignment::None | ColumnAlignment::Left => Alignment::Left,
    }
}

/// Anything but the web (files, scripts, mail, relative paths) is not offered as a link.
fn web_link(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once("://")?;
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    web.then(|| url.to_owned())
}
