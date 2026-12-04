use super::*;

fn unc(input: &str) -> String {
    normalize_share(input).unwrap()
}

#[test]
fn every_spelling_becomes_a_unc_path() {
    assert_eq!(unc(r"\\srv\share"), r"\\srv\share");
    assert_eq!(unc("//srv/share"), r"\\srv\share");
    assert_eq!(unc("smb://srv/share"), r"\\srv\share");
    assert_eq!(unc("  SMB://srv/share  "), r"\\srv\share");
}

#[test]
fn a_sub_folder_is_kept() {
    assert_eq!(unc("//srv/share/dir/sub"), r"\\srv\share\dir\sub");
    assert_eq!(unc("smb://srv/share/dir/"), r"\\srv\share\dir");
}

#[test]
fn the_user_name_of_an_smb_url_is_dropped() {
    assert_eq!(unc("smb://me@srv/share"), r"\\srv\share");
    assert_eq!(unc("smb://dom;me:pw@srv/share"), r"\\srv\share");
}

#[test]
fn smb_urls_are_percent_decoded() {
    assert_eq!(unc("smb://srv/my%20share"), r"\\srv\my share");
}

#[test]
fn refusals_name_the_problem() {
    assert_eq!(normalize_share(""), Err(ShareError::Empty));
    assert_eq!(normalize_share("   "), Err(ShareError::Empty));
    assert_eq!(normalize_share(r"\\"), Err(ShareError::Empty));
    assert_eq!(normalize_share("srv/share"), Err(ShareError::NotAShare));
    assert_eq!(
        normalize_share("http://srv/share"),
        Err(ShareError::NotAShare)
    );
    assert_eq!(normalize_share("smb://srv"), Err(ShareError::MissingShare));
    assert_eq!(normalize_share(r"\\srv"), Err(ShareError::MissingShare));
}

#[test]
fn control_characters_are_refused_even_when_escaped() {
    assert_eq!(
        normalize_share("//srv/sh\u{7}are"),
        Err(ShareError::ControlCharacter)
    );
    assert_eq!(
        normalize_share("smb://srv/sh%0Aare"),
        Err(ShareError::ControlCharacter)
    );
}

#[test]
fn every_error_has_a_message() {
    for error in [
        ShareError::Empty,
        ShareError::NotAShare,
        ShareError::MissingShare,
        ShareError::ControlCharacter,
    ] {
        assert!(!error.to_string().is_empty());
    }
}
