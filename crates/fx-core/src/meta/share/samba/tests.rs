use super::*;
use std::sync::Mutex;

/// Answers from a script and records what was run.
#[derive(Debug, Default)]
struct Fake {
    info: String,
    guests: bool,
    /// Subcommand of `net usershare` that fails, and its message.
    fails: Option<(&'static str, &'static str)>,
    missing: bool,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Runner for Fake {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<CommandOutput> {
        if self.missing {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut call = vec![program.to_owned()];
        call.extend(args.iter().map(|a| (*a).to_owned()));
        self.calls.lock().unwrap().push(call);
        if let Some((sub, message)) = self.fails.filter(|(sub, _)| args.get(1) == Some(sub)) {
            return Ok(CommandOutput {
                ok: false,
                stdout: String::new(),
                stderr: format!("{message} ({sub})\n"),
            });
        }
        let stdout = match program {
            "testparm" if self.guests => "Yes\n".to_owned(),
            "testparm" => "No\n".to_owned(),
            "net" if args[1] == "info" => self.info.clone(),
            _ => String::new(),
        };
        Ok(CommandOutput {
            ok: true,
            stdout,
            stderr: String::new(),
        })
    }
}

impl Fake {
    fn changes(&self) -> Vec<Vec<String>> {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter(|c| c[0] == "net" && c[2] != "info")
            .map(|c| c[2..].to_vec())
            .collect()
    }
}

const INFO: &str = "[website]\npath=/srv/website\ncomment=Our site\nusershare_acl=Everyone:R,PC\\sam:f,PC\\kim:D,\nguest_ok=y\n\n[music]\npath=/srv/music\ncomment=\nusershare_acl=Everyone:F,\nguest_ok=n\n";

fn settings(name: &str) -> Settings {
    Settings {
        name: name.into(),
        comment: String::new(),
        access: vec![
            ("Everyone".into(), Access::Read),
            ("sam".into(), Access::Full),
        ],
        guest: true,
    }
}

#[test]
fn the_info_output_is_read() {
    let shares = parse_info(INFO);
    assert_eq!(shares.len(), 2);
    assert_eq!(shares[0].path, "/srv/website");
    assert_eq!(shares[0].settings.comment, "Our site");
    assert!(shares[0].settings.guest);
    assert_eq!(
        shares[0].settings.access,
        [
            ("Everyone".to_owned(), Access::Read),
            ("PC\\sam".to_owned(), Access::Full),
            ("PC\\kim".to_owned(), Access::Deny),
        ]
    );
    assert!(!shares[1].settings.guest);
}

#[test]
fn malformed_info_yields_no_made_up_shares() {
    assert!(parse_info("").is_empty());
    assert!(parse_info("path=/srv\ngarbage\n").is_empty());
    assert!(parse_info("[nopath]\ncomment=x\n").is_empty());
    let odd = parse_info("[a]\npath=/a\nusershare_acl=noletter,x:Q,:,\n");
    assert!(odd[0].settings.access.is_empty());
}

#[test]
fn names_that_would_be_misread_are_refused() {
    assert!(valid_name("My share"));
    for bad in ["", "-x", " a", "a ", "a,b", "a:b", "a/b", "a[b", "a\nb"] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    assert!(!valid_name(&"a".repeat(81)));
    for good in ["sam", "PC\\sam", "Unix Group\\staff", "Everyone"] {
        assert!(valid_user(good), "{good:?}");
    }
    for bad in ["", "-sam", "a,b", "a:F", "a=b", " sam", "a\tb"] {
        assert!(!valid_user(bad), "{bad:?}");
    }
    assert!(valid_comment("") && valid_comment("a, b: c"));
    assert!(!valid_comment("-l") && !valid_comment("a\nguest_ok=y"));
}

#[test]
fn a_suggested_name_is_always_usable() {
    assert_eq!(suggested_name("website"), "website");
    assert_eq!(suggested_name("- a:b "), "a_b");
    assert_eq!(suggested_name("--"), "share");
    for folder in ["[x]", "- -", "a\nb", &"é".repeat(200)] {
        assert!(valid_name(&suggested_name(folder)), "{folder:?}");
    }
}

#[test]
fn the_first_problem_of_settings_is_named() {
    assert_eq!(check(&settings("ok")), Ok(()));
    assert_eq!(check(&settings("-no")), Err(Problem::Name));
    let mut bad = settings("ok");
    bad.access.push(("a,b".into(), Access::Read));
    assert_eq!(check(&bad), Err(Problem::User("a,b".into())));
    bad.comment = "-x".into();
    assert_eq!(check(&bad), Err(Problem::Comment));
}

#[test]
fn another_folder_keeps_its_name() {
    let all = parse_info(INFO);
    let path = Path::new("/srv/new");
    assert!(name_taken(&all, "Music", path, None));
    assert!(!name_taken(&all, "music", Path::new("/srv/music/"), None));
    assert!(!name_taken(&all, "music", path, Some("MUSIC")));
    let taken = plan(path, None, &all, Some(&settings("music")));
    assert_eq!(taken, Err(Problem::NameTaken));
}

#[test]
fn a_new_name_is_added_before_the_old_one_goes() {
    let path = Path::new("/srv/website");
    let steps = plan(path, Some("website"), &[], Some(&settings("site"))).unwrap();
    assert!(matches!(&steps[0], Step::Add(s) if s.settings.name == "site"));
    assert_eq!(steps[1], Step::Delete("website".into()));
    let same = plan(path, Some("website"), &[], Some(&settings("Website"))).unwrap();
    assert_eq!(same.len(), 1);
    assert_eq!(
        plan(path, Some("website"), &[], None),
        Ok(vec![Step::Delete("website".into())])
    );
    assert_eq!(plan(path, None, &[], None), Ok(Vec::new()));
    let relative = plan(Path::new("srv"), None, &[], Some(&settings("a")));
    assert_eq!(relative, Err(Problem::Path));
}

#[test]
fn sharing_passes_every_value_as_its_own_argument() {
    let fake = Fake {
        guests: true,
        ..Fake::default()
    };
    apply(&fake, Path::new("/srv/a b"), None, Some(&settings("a b"))).unwrap();
    let expected = [
        "add",
        "a b",
        "/srv/a b",
        "",
        "Everyone:R,sam:F",
        "guest_ok=y",
    ];
    assert_eq!(fake.changes(), [expected.map(str::to_owned).to_vec()]);
}

#[test]
fn guests_are_dropped_where_samba_does_not_allow_them() {
    let fake = Fake::default();
    apply(&fake, Path::new("/srv/a"), None, Some(&settings("a"))).unwrap();
    assert_eq!(fake.changes()[0].last().unwrap(), "guest_ok=n");
}

#[test]
fn invalid_settings_run_no_change() {
    let fake = Fake::default();
    let failure = apply(&fake, Path::new("/srv/a"), None, Some(&settings("-a"))).unwrap_err();
    assert!(matches!(failure.error, Error::Problem(Problem::Name)));
    let failure = apply(&fake, Path::new("/srv/a"), Some("-f"), None).unwrap_err();
    assert!(!failure.changed);
    assert!(fake.changes().is_empty());
}

#[test]
fn a_refused_add_keeps_the_old_share() {
    let fake = Fake {
        fails: Some(("add", "no")),
        ..Fake::default()
    };
    let wanted = settings("new");
    let failure = apply(&fake, Path::new("/srv/a"), Some("old"), Some(&wanted)).unwrap_err();
    assert!(!failure.changed);
    assert!(matches!(failure.error, Error::Command(m) if m == "no (add)"));
    assert_eq!(fake.changes().len(), 1);
}

#[test]
fn a_failed_second_step_counts_as_a_change() {
    let fake = Fake {
        fails: Some(("delete", "busy")),
        ..Fake::default()
    };
    let wanted = settings("new");
    let failure = apply(&fake, Path::new("/srv/a"), Some("old"), Some(&wanted)).unwrap_err();
    assert!(failure.changed);
}

#[test]
fn an_unreadable_list_stops_the_apply() {
    for fake in [
        Fake {
            missing: true,
            ..Fake::default()
        },
        Fake {
            fails: Some(("info", "disabled")),
            ..Fake::default()
        },
    ] {
        let failure = apply(&fake, Path::new("/srv/a"), None, Some(&settings("a"))).unwrap_err();
        assert!(!failure.changed);
        assert!(fake.changes().is_empty());
    }
}

#[test]
fn the_query_finds_the_share_of_the_folder() {
    let fake = Fake {
        info: INFO.into(),
        guests: true,
        ..Fake::default()
    };
    let samba = query(&fake, Path::new("/srv/music"));
    assert_eq!(samba.status, Status::Ready);
    assert_eq!(samba.share.unwrap().settings.name, "music");
    assert_eq!((samba.guests_allowed, samba.running), (true, Some(true)));
    assert_eq!(query(&fake, Path::new("/srv")).share, None);
}

#[test]
fn the_query_tells_why_sharing_is_not_possible() {
    let missing = Fake {
        missing: true,
        ..Fake::default()
    };
    assert_eq!(query(&missing, Path::new("/a")).status, Status::Missing);
    let denied = Fake {
        fails: Some(("info", "Error Permission denied")),
        ..Fake::default()
    };
    assert_eq!(query(&denied, Path::new("/a")).status, Status::NotAllowed);
    let disabled = Fake {
        fails: Some(("info", "usershares are disabled")),
        ..Fake::default()
    };
    let status = query(&disabled, Path::new("/a")).status;
    assert_eq!(
        status,
        Status::Unusable("usershares are disabled (info)".into())
    );
}

#[test]
fn the_install_command_follows_the_distribution() {
    assert_eq!(
        install_command("ID=ubuntu\nID_LIKE=debian\n"),
        "sudo apt install samba"
    );
    assert_eq!(
        install_command("ID=\"rocky\"\nID_LIKE=\"rhel fedora\"\n"),
        "sudo dnf install samba"
    );
    assert_eq!(install_command("ID=arch\n"), "sudo pacman -S samba");
    assert_eq!(
        install_command("ID_LIKE=\"opensuse suse\"\n"),
        "sudo zypper install samba"
    );
    assert_eq!(install_command(""), "sudo apt install samba");
}

#[test]
fn a_pasted_name_cannot_break_out_of_its_word() {
    assert_eq!(shell_word("alex.k-1"), "alex.k-1");
    assert_eq!(shell_word("a;rm -rf"), "'a;rm -rf'");
    assert_eq!(shell_word("o'brien"), r"'o'\''brien'");
    assert_eq!(shell_word("-x"), "'-x'");
}

#[test]
fn an_empty_access_list_is_refused_and_a_single_denial_is_not() {
    let fake = Fake::default();
    let mut wanted = settings("a");
    wanted.access.clear();
    assert_eq!(check(&wanted), Err(Problem::NoAccess));
    let failure = apply(&fake, Path::new("/srv/a"), Some("a"), Some(&wanted)).unwrap_err();
    assert!(matches!(failure.error, Error::Problem(Problem::NoAccess)));
    assert!(fake.changes().is_empty());
    wanted.access.push(("sam".to_owned(), Access::Deny));
    assert_eq!(check(&wanted), Ok(()));
}

#[derive(Debug)]
struct Unstartable;

impl Runner for Unstartable {
    fn run(&self, _program: &str, _args: &[&str]) -> io::Result<CommandOutput> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

#[test]
fn a_net_that_cannot_be_started_is_not_called_missing() {
    let status = query(&Unstartable, Path::new("/a")).status;
    assert!(matches!(status, Status::Unusable(_)), "{status:?}");
}

#[test]
fn applying_passes_on_why_samba_is_unusable() {
    let fake = Fake {
        fails: Some(("info", "disabled")),
        ..Fake::default()
    };
    let failure = apply(&fake, Path::new("/srv/a"), None, Some(&settings("a"))).unwrap_err();
    assert!(matches!(failure.error, Error::Command(m) if m == "disabled (info)"));
}
