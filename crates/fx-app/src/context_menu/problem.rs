use crate::i18n::{t, tr};
use std::fmt;

/// Why an entry, or a file holding entries, cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The parser's own message.
    Syntax(String),
    NoLabel,
    NoKind,
    NoCommand,
    ProgramPlaceholder,
    RelativeProgram,
    UnknownPlaceholder(String),
    PathsNotWhole,
    MixedPaths,
    ShellPlaceholder,
}

impl Problem {
    /// The reason in the current language.
    pub fn message(&self) -> String {
        match self {
            Self::Syntax(error) => tr("context_menu.problem.syntax", &[("error", error)]),
            Self::NoLabel => t("context_menu.problem.no_label").to_owned(),
            Self::NoKind => t("context_menu.problem.no_kind").to_owned(),
            Self::NoCommand => t("context_menu.problem.no_command").to_owned(),
            Self::ProgramPlaceholder => t("context_menu.problem.program_placeholder").to_owned(),
            Self::RelativeProgram => t("context_menu.problem.relative_program").to_owned(),
            Self::UnknownPlaceholder(name) => tr(
                "context_menu.problem.unknown_placeholder",
                &[("placeholder", &format!("{{{name}}}"))],
            ),
            Self::PathsNotWhole => t("context_menu.problem.paths_not_whole").to_owned(),
            Self::MixedPaths => t("context_menu.problem.mixed_paths").to_owned(),
            Self::ShellPlaceholder => t("context_menu.problem.shell_placeholder").to_owned(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}
