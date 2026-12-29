use super::super::loader::{Cancel, Outcome, PreviewLoader, Source, has_extension};
use super::super::{PREVIEW_MAX_BYTES, Preview, text_loader};
use super::parse::parse;
use std::path::Path;

const EXTENSIONS: [&str; 4] = ["md", "markdown", "mdown", "mkd"];

pub(crate) struct MarkdownLoader;

impl PreviewLoader for MarkdownLoader {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        if !self.renders(source.path) {
            return Outcome::Pass;
        }
        match text_loader::read_decoded(source.path, PREVIEW_MAX_BYTES, cancel) {
            Ok(head) => Outcome::Done(Preview::Markdown {
                document: parse(&head.text),
                truncated: head.truncated,
                encoding: head.encoding,
                size: source.size(),
            }),
            Err(outcome) => outcome,
        }
    }

    fn renders(&self, path: &Path) -> bool {
        has_extension(path, &EXTENSIONS)
    }
}
