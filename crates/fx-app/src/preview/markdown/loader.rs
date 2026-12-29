use super::super::loader::{Cancel, Outcome, PreviewLoader, Source};
use super::super::{Preview, text_loader};
use super::parse::parse;
use std::path::Path;

const EXTENSIONS: [&str; 4] = ["md", "markdown", "mdown", "mkd"];

pub(crate) struct MarkdownLoader;

impl PreviewLoader for MarkdownLoader {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        if !is_markdown(source.path) {
            return Outcome::Pass;
        }
        match text_loader::read_decoded(source.path, cancel) {
            Ok(head) => Outcome::Done(Preview::Markdown {
                document: parse(&head.text),
                truncated: head.truncated,
                encoding: head.encoding,
                size: source.size(),
            }),
            Err(outcome) => outcome,
        }
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|m| e.eq_ignore_ascii_case(m)))
}
