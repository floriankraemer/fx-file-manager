//! The Linux mount table (`/proc/self/mountinfo`).

use crate::volume::{FsCaps, FsKind};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub mount_point: PathBuf,
    /// `major:minor` of the device.
    pub device: String,
    pub fs_type: String,
    pub source: String,
    /// Per-mount options followed by the filesystem's own.
    pub options: String,
}

impl Mount {
    /// False where owner and mode are made up from the mount options.
    pub fn stores_permissions(&self) -> bool {
        let has = |wanted: &str| self.options.split([',', ';']).any(|o| o == wanted);
        match self.fs_type.as_str() {
            "fuseblk" => false,
            // WSL mounts Windows drives over 9p; only its `metadata` option keeps Unix permissions.
            "9p" if has("aname=drvfs") => has("metadata"),
            name => FsCaps::for_fs(FsKind::from_name(name)).posix_perms,
        }
    }
}

/// Lines that do not look like mounts are skipped.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Mount> {
    let (head, tail) = line.split_once(" - ")?;
    let mut head = head.split(' ').skip(2);
    let device = head.next()?;
    let mount_point = head.nth(1)?;
    let options = head.next()?;
    let mut tail = tail.split(' ');
    let (fs_type, source, own) = (tail.next()?, tail.next()?, tail.next()?);
    Some(Mount {
        mount_point: unescape(mount_point).into(),
        device: device.to_owned(),
        fs_type: fs_type.to_owned(),
        source: unescape(source),
        options: merge_options(options, own),
    })
}

fn merge_options(mount: &str, own: &str) -> String {
    let mut all: Vec<&str> = mount.split(',').collect();
    for option in own.split(',') {
        if !all.contains(&option) {
            all.push(option);
        }
    }
    all.join(",")
}

/// The table writes space, tab, newline and backslash as `\ooo`.
fn unescape(field: &str) -> String {
    let mut parts = field.split('\\');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let code = part.get(..3).and_then(|d| u8::from_str_radix(d, 8).ok());
        match code {
            Some(byte) => {
                out.push(char::from(byte));
                out.push_str(&part[3..]);
            }
            None => {
                out.push('\\');
                out.push_str(part);
            }
        }
    }
    out
}

/// The mount holding `path`: the deepest mount point, and of equal ones the last mounted.
pub fn mount_for<'a>(mounts: &'a [Mount], path: &Path) -> Option<&'a Mount> {
    mounts
        .iter()
        .filter(|m| path.starts_with(&m.mount_point))
        .max_by_key(|m| m.mount_point.components().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
25 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw,errors=remount-ro
40 25 8:1 / /media/US\\040B rw,nosuid shared:2 master:3 - vfat /dev/sda1 rw,uid=1000
41 25 0:5 / /media/US\\040B rw - tmpfs tmpfs rw
garbage line
42 25 0:6 / /short rw - ext4
";

    #[test]
    fn fields_options_and_escapes_are_parsed() {
        let mounts = parse_mountinfo(TABLE);
        assert_eq!(mounts.len(), 3);
        assert_eq!(
            mounts[0],
            Mount {
                mount_point: "/".into(),
                device: "259:2".into(),
                fs_type: "ext4".into(),
                source: "/dev/nvme0n1p2".into(),
                options: "rw,relatime,errors=remount-ro".into(),
            }
        );
        assert_eq!(mounts[1].mount_point, Path::new("/media/US B"));
        assert_eq!(mounts[1].options, "rw,nosuid,uid=1000");
    }

    #[test]
    fn escapes_that_are_not_octal_stay_as_written() {
        assert_eq!(unescape("a\\134b"), "a\\b");
        assert_eq!(unescape("a\\9zz"), "a\\9zz");
        assert_eq!(unescape("a\\1"), "a\\1");
    }

    #[test]
    fn the_deepest_and_latest_mount_wins() {
        let mounts = parse_mountinfo(TABLE);
        let found = |p: &str| mount_for(&mounts, Path::new(p)).map(|m| m.fs_type.as_str());
        assert_eq!(found("/media/US B/x"), Some("tmpfs"));
        assert_eq!(found("/media/US Bx"), Some("ext4"));
        assert_eq!(found("relative"), None);
    }

    #[test]
    fn permission_support_depends_on_filesystem_and_options() {
        let stores = |fs: &str, options: &str| {
            Mount {
                mount_point: "/".into(),
                device: String::new(),
                fs_type: fs.into(),
                source: String::new(),
                options: options.into(),
            }
            .stores_permissions()
        };
        assert!(stores("ext4", "rw"));
        assert!(!stores("vfat", "rw"));
        assert!(!stores("exfat", "rw"));
        assert!(!stores("fuseblk", "rw"));
        assert!(!stores("cifs", "rw"));
        assert!(stores("9p", "rw,trans=virtio"));
        assert!(!stores("9p", "rw,aname=drvfs;path=C:\\;uid=1000"));
        assert!(stores("9p", "rw,aname=drvfs;metadata;uid=1000"));
    }
}
