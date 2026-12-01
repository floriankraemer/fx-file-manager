use super::*;

#[derive(Debug)]
struct Fake {
    listing: &'static str,
    ok: bool,
}

impl Runner for Fake {
    fn run(&self, program: &str, _args: &[&str]) -> io::Result<CommandOutput> {
        let ok = self.ok && program != "launchctl";
        Ok(CommandOutput {
            ok,
            stdout: self.listing.to_owned(),
            stderr: "refused".to_owned(),
        })
    }
}

const WINDOWS: &str = "S\twebsite\tC:\\Users\\alex\\Web\r\nA\twebsite\tEveryone\tAccessAllowed\t1179817\r\nA\twebsite\tPC\\sam\tAccessAllowed\t2032127\r\nA\twebsite\tPC\\kim\tAccessDenied\t2032127\r\nA\twebsite\tPC\\jo\tAccessAllowed\t1245631\r\nA\twebsite\tPC\\x\tAccessAllowed\t1\r\nS\tother\tD:\\\r\nA\tother\tEveryone\tAccessAllowed\t2032127\r\n";

#[test]
fn the_windows_share_of_a_folder_lists_its_accounts() {
    let fake = Fake {
        listing: WINDOWS,
        ok: true,
    };
    let share = read_windows(&fake, Path::new("c:\\users\\alex\\web\\")).unwrap();
    assert_eq!(share.name.as_deref(), Some("website"));
    let levels: Vec<Level> = share.access.iter().map(|(_, level)| *level).collect();
    use Level::{Change, Denied, Full, Read, Special};
    assert_eq!(levels, [Read, Full, Denied, Change, Special]);
}

#[test]
fn an_unshared_windows_folder_has_no_accounts() {
    let fake = Fake {
        listing: WINDOWS,
        ok: true,
    };
    let share = read_windows(&fake, Path::new("C:\\Users")).unwrap();
    assert_eq!(share, NativeShare::default());
}

#[test]
fn a_refused_listing_is_an_error() {
    let fake = Fake {
        listing: "",
        ok: false,
    };
    let error = read_windows(&fake, Path::new("C:\\a")).unwrap_err();
    assert_eq!(error.to_string(), "refused");
    assert!(read_mac(&fake, Path::new("/a"), None).is_err());
}

const MAC: &str = "\t\tList of Share Points\nname:\t\tPublic\npath:\t\t/Users/alex/Public\n\tafp:\t{\n\t\tname:\tafpname\n\t\tshared:\t0\n\t}\n\tsmb:\t{\n\t\tname:\talex Public\n\t\tshared:\t1\n\t}\nname:\t\tOff\npath:\t\t/Users/alex/Off\n\tsmb:\t{\n\t\tshared:\t0\n\t}\n";

#[test]
fn the_mac_share_takes_access_from_the_folder_mode() {
    let fake = Fake {
        listing: MAC,
        ok: true,
    };
    let owner = Some(("alex", "staff", 0o742));
    let share = read_mac(&fake, Path::new("/Users/alex/Public"), owner).unwrap();
    assert_eq!(share.name.as_deref(), Some("alex Public"));
    assert_eq!(share.service_on, Some(false));
    assert_eq!(
        share.access,
        [
            ("alex".to_owned(), Level::ReadWrite),
            ("staff".to_owned(), Level::Read),
            ("Everyone".to_owned(), Level::Write),
        ]
    );
    assert_eq!(mode_level(0), Level::NoAccess);
}

#[test]
fn a_mac_point_not_offered_over_smb_is_not_shared() {
    let fake = Fake {
        listing: MAC,
        ok: true,
    };
    let owner = Some(("alex", "staff", 0o755));
    let share = read_mac(&fake, Path::new("/Users/alex/Off"), owner).unwrap();
    assert_eq!((share.name, share.access.len()), (None, 0));
}

#[test]
fn a_mac_point_without_an_smb_name_goes_by_its_own() {
    let fake = Fake {
        listing: "name:\t\tPlain\npath:\t\t/Users/alex/Plain\n\tsmb:\t{\n\t\tshared:\t1\n\t}\n",
        ok: true,
    };
    let share = read_mac(&fake, Path::new("/Users/alex/Plain"), None).unwrap();
    assert_eq!(share.name.as_deref(), Some("Plain"));
}
