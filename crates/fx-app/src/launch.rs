//! Command line of the GUI: `fx-gui [--single-instance | --no-single-instance] [--] [FOLDER]`.

use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub folder: Option<PathBuf>,
    /// `None` leaves the choice to the `single_instance` setting.
    pub single_instance: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownOption(pub OsString);

impl std::fmt::Display for UnknownOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown option {:?}", self.0)
    }
}

impl Launch {
    /// Parses the arguments after the program name. The last option of a kind wins, `--` ends the
    /// options so a folder can be named like one, and only the first folder is used.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UnknownOption> {
        let mut launch = Self::default();
        let mut options = true;
        for arg in args {
            match arg.to_str().filter(|_| options) {
                Some("--") => options = false,
                Some("--single-instance") => launch.single_instance = Some(true),
                Some("--no-single-instance") => launch.single_instance = Some(false),
                Some(unknown) if unknown.starts_with("--") => return Err(UnknownOption(arg)),
                _ => {
                    launch.folder.get_or_insert_with(|| PathBuf::from(arg));
                }
            }
        }
        Ok(launch)
    }

    /// The flag wins over the setting.
    pub fn single_instance_enabled(&self, setting: bool) -> bool {
        self.single_instance.unwrap_or(setting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Launch, UnknownOption> {
        Launch::parse(args.iter().map(OsString::from))
    }

    fn launch(folder: Option<&str>, single_instance: Option<bool>) -> Launch {
        Launch {
            folder: folder.map(PathBuf::from),
            single_instance,
        }
    }

    #[test]
    fn no_arguments_change_nothing() {
        assert_eq!(parse(&[]), Ok(launch(None, None)));
    }

    #[test]
    fn a_folder_alone_is_the_start_folder() {
        assert_eq!(parse(&["/usr"]), Ok(launch(Some("/usr"), None)));
    }

    #[test]
    fn flag_and_folder_work_in_either_order() {
        let expected = Ok(launch(Some("/usr"), Some(true)));
        assert_eq!(parse(&["--single-instance", "/usr"]), expected);
        assert_eq!(parse(&["/usr", "--single-instance"]), expected);
    }

    #[test]
    fn the_last_flag_wins() {
        let args = ["--single-instance", "--no-single-instance"];
        assert_eq!(parse(&args), Ok(launch(None, Some(false))));
    }

    #[test]
    fn double_dash_lets_a_folder_look_like_an_option() {
        let expected = Ok(launch(Some("--single-instance"), None));
        assert_eq!(parse(&["--", "--single-instance"]), expected);
    }

    #[test]
    fn unknown_options_are_refused_but_single_dash_names_are_folders() {
        assert_eq!(
            parse(&["--bogus"]),
            Err(UnknownOption(OsString::from("--bogus")))
        );
        assert_eq!(parse(&["-x"]), Ok(launch(Some("-x"), None)));
    }

    #[test]
    fn only_the_first_folder_counts() {
        assert_eq!(parse(&["/a", "/b"]), Ok(launch(Some("/a"), None)));
    }

    #[test]
    fn the_flag_wins_over_the_setting() {
        assert!(launch(None, Some(true)).single_instance_enabled(false));
        assert!(!launch(None, Some(false)).single_instance_enabled(true));
        assert!(launch(None, None).single_instance_enabled(true));
        assert!(!launch(None, None).single_instance_enabled(false));
    }
}
