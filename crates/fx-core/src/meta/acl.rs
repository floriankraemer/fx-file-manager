//! Access control lists: Linux `system.posix_acl_*` attributes and the text macOS prints.

const VERSION: u32 = 2;
const ENTRY: usize = 8;
const TAG_USER_OBJ: u16 = 0x01;
const TAG_USER: u16 = 0x02;
const TAG_GROUP_OBJ: u16 = 0x04;
const TAG_GROUP: u16 = 0x08;
const TAG_MASK: u16 = 0x10;
const TAG_OTHER: u16 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AclWho {
    User(u32),
    Group(u32),
    Mask,
}

/// One entry that says more than the permission bits do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawAcl {
    pub who: AclWho,
    pub perms: u16,
    /// Handed down to new entries of a folder.
    pub default: bool,
}

/// An entry ready to show, e.g. `user:sam` / `rw-`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AclRow {
    pub who: String,
    pub perms: String,
}

impl RawAcl {
    /// Names the entry; an id without a name stays a number.
    pub fn row(
        self,
        user: impl Fn(u32) -> Option<String>,
        group: impl Fn(u32) -> Option<String>,
    ) -> AclRow {
        let name = |found: Option<String>, id: u32| found.unwrap_or_else(|| id.to_string());
        let who = match self.who {
            AclWho::User(id) => format!("user:{}", name(user(id), id)),
            AclWho::Group(id) => format!("group:{}", name(group(id), id)),
            AclWho::Mask => "mask".to_owned(),
        };
        let prefix = if self.default { "default:" } else { "" };
        let bit = |mask: u16, c: char| if self.perms & mask != 0 { c } else { '-' };
        AclRow {
            who: format!("{prefix}{who}"),
            perms: [bit(4, 'r'), bit(2, 'w'), bit(1, 'x')].iter().collect(),
        }
    }
}

/// Named users, named groups and the mask. `None` when the bytes are not an ACL of the known version.
pub fn parse_posix_acl(bytes: &[u8], default: bool) -> Option<Vec<RawAcl>> {
    let (header, entries) = bytes.split_first_chunk::<4>()?;
    let (entries, rest) = entries.as_chunks::<ENTRY>();
    if u32::from_le_bytes(*header) != VERSION || !rest.is_empty() {
        return None;
    }
    let parsed: Option<Vec<_>> = entries
        .iter()
        .map(|entry| parse_entry(entry, default))
        .collect();
    Some(parsed?.into_iter().flatten().collect())
}

/// The rows of `acl_to_text` on macOS: `tag:uuid:name:id:verdict[,flags]:permissions`.
/// The header and lines that do not look like entries are skipped.
pub fn parse_macos_acl(text: &str) -> Vec<AclRow> {
    text.lines().filter_map(parse_macos_entry).collect()
}

fn parse_macos_entry(line: &str) -> Option<AclRow> {
    let fields: Vec<&str> = line.split(':').collect();
    let [tag, _uuid, name, id, verdict, permissions] = fields[..] else {
        return None;
    };
    let name = if name.is_empty() { id } else { name };
    let verdict = verdict.split(',').next()?;
    Some(AclRow {
        who: format!("{tag}:{name}"),
        perms: format!("{verdict} {}", permissions.replace(',', ", ")),
    })
}

/// `Ok(None)` for the base entries the permission bits already show.
fn parse_entry(entry: &[u8; ENTRY], default: bool) -> Option<Option<RawAcl>> {
    let tag = u16::from_le_bytes([entry[0], entry[1]]);
    let perms = u16::from_le_bytes([entry[2], entry[3]]);
    let id = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
    let who = match tag {
        TAG_USER => AclWho::User(id),
        TAG_GROUP => AclWho::Group(id),
        TAG_MASK => AclWho::Mask,
        TAG_USER_OBJ | TAG_GROUP_OBJ | TAG_OTHER => return Some(None),
        _ => return None,
    };
    Some(Some(RawAcl {
        who,
        perms,
        default,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acl(version: u32, entries: &[(u16, u16, u32)]) -> Vec<u8> {
        let mut out = version.to_le_bytes().to_vec();
        for (tag, perm, id) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(perm.to_le_bytes());
            out.extend(id.to_le_bytes());
        }
        out
    }

    #[test]
    fn named_entries_and_mask_are_kept_and_base_entries_skipped() {
        let bytes = acl(
            2,
            &[
                (0x01, 7, 0),
                (0x02, 6, 1001),
                (0x04, 5, 0),
                (0x08, 5, 70_000),
                (0x10, 7, 0),
                (0x20, 4, 0),
            ],
        );
        let parsed = parse_posix_acl(&bytes, false).unwrap();
        let who: Vec<_> = parsed.iter().map(|e| (e.who, e.perms)).collect();
        assert_eq!(
            who,
            [
                (AclWho::User(1001), 6),
                (AclWho::Group(70_000), 5),
                (AclWho::Mask, 7)
            ]
        );
    }

    #[test]
    fn malformed_attributes_are_rejected() {
        assert_eq!(parse_posix_acl(&[], false), None);
        assert_eq!(parse_posix_acl(&[2, 0, 0], false), None);
        assert_eq!(parse_posix_acl(&acl(1, &[]), false), None);
        let mut truncated = acl(2, &[(0x02, 6, 1)]);
        truncated.pop();
        assert_eq!(parse_posix_acl(&truncated, false), None);
        assert_eq!(parse_posix_acl(&acl(2, &[(0x40, 6, 1)]), false), None);
        assert_eq!(parse_posix_acl(&acl(2, &[]), false), Some(Vec::new()));
    }

    #[test]
    fn macos_entries_show_who_and_what() {
        let text = "!#acl 1\n\
            group:ABCDEFAB-0000:everyone:12:deny:delete\n\
            user:FFFFEEEE-0000:sam:501:allow,file_inherit:read,list,search\n\
            user:FFFFEEEE-0001::502:allow:write\n";
        let rows: Vec<_> = parse_macos_acl(text)
            .into_iter()
            .map(|row| format!("{}|{}", row.who, row.perms))
            .collect();
        assert_eq!(
            rows,
            [
                "group:everyone|deny delete",
                "user:sam|allow read, list, search",
                "user:502|allow write"
            ]
        );
    }

    #[test]
    fn text_that_is_not_a_macos_acl_has_no_rows() {
        for text in [
            "",
            "!#acl 1",
            "user:a:b:1:allow",
            "a:b:c:d:e:f:g",
            "garbage",
        ] {
            assert!(parse_macos_acl(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn rows_use_names_and_fall_back_to_ids() {
        let named = |id| (id == 1).then(|| "sam".to_owned());
        let groups = |id| (id == 2).then(|| "design".to_owned());
        let row = |who, perms, default| {
            let row = RawAcl {
                who,
                perms,
                default,
            }
            .row(named, groups);
            format!("{} {}", row.who, row.perms)
        };
        assert_eq!(row(AclWho::User(1), 6, false), "user:sam rw-");
        assert_eq!(row(AclWho::User(9), 4, false), "user:9 r--");
        assert_eq!(row(AclWho::Group(2), 5, false), "group:design r-x");
        assert_eq!(row(AclWho::Group(1), 2, false), "group:1 -w-");
        assert_eq!(row(AclWho::Mask, 1, true), "default:mask --x");
        assert_eq!(row(AclWho::Mask, 0, false), "mask ---");
    }
}
