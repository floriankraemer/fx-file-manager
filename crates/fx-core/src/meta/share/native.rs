//! The shares of Windows and macOS, read only: changing them needs an administrator.

use super::{CommandOutput, Runner};
use std::io;
use std::path::Path;

/// What an account may do with a share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Full,
    Change,
    ReadWrite,
    Read,
    Write,
    NoAccess,
    Denied,
    Special,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeShare {
    /// `None` when the folder is not shared.
    pub name: Option<String>,
    pub access: Vec<(String, Level)>,
    /// Whether the file sharing service runs; `None` when not known.
    pub service_on: Option<bool>,
}

// Share files live in the registry, readable without elevation; the script holds no input of ours.
const WINDOWS_SCRIPT: &str = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
$ErrorActionPreference='Stop'
$root='HKLM:\SYSTEM\CurrentControlSet\Services\LanmanServer\Shares'
$shares=Get-Item $root
$security=Get-Item "$root\Security" -ErrorAction SilentlyContinue
foreach($name in $shares.GetValueNames()){
 $path=($shares.GetValue($name)|Where-Object{$_ -like 'Path=*'}) -replace '^Path=',''
 "S`t$name`t$path"
 $bytes=if($security){$security.GetValue($name)}
 if(-not $bytes){continue}
 foreach($ace in (New-Object Security.AccessControl.RawSecurityDescriptor($bytes,0)).DiscretionaryAcl){
  $who=try{$ace.SecurityIdentifier.Translate([Security.Principal.NTAccount]).Value}catch{$ace.SecurityIdentifier.Value}
  "A`t$name`t$who`t$($ace.AceQualifier)`t$($ace.AccessMask)"
 }
}"#;

const FULL_ACCESS: u32 = 0x001F_01FF;
const CHANGE_ACCESS: u32 = 0x0013_01BF;
const READ_ACCESS: u32 = 0x0012_00A9;

fn checked(output: io::Result<CommandOutput>) -> io::Result<String> {
    let output = output?;
    match output.ok {
        true => Ok(output.stdout),
        false => Err(io::Error::other(output.stderr.trim().to_owned())),
    }
}

fn windows_level(qualifier: &str, mask: &str) -> Level {
    if qualifier == "AccessDenied" {
        return Level::Denied;
    }
    match mask.parse::<i64>().map(|m| m as u32) {
        Ok(FULL_ACCESS) => Level::Full,
        Ok(CHANGE_ACCESS) => Level::Change,
        Ok(READ_ACCESS) => Level::Read,
        _ => Level::Special,
    }
}

/// Windows paths ignore case and a trailing separator.
fn windows_path(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

fn parse_windows(text: &str, path: &str) -> NativeShare {
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    let wanted = windows_path(path);
    let name = rows.iter().find_map(|row| match row.as_slice() {
        ["S", name, at] if windows_path(at) == wanted => Some(*name),
        _ => None,
    });
    let access = rows.iter().filter_map(|row| match row.as_slice() {
        ["A", share, who, qualifier, mask] if Some(*share) == name => {
            Some(((*who).to_owned(), windows_level(qualifier, mask)))
        }
        _ => None,
    });
    NativeShare {
        access: access.collect(),
        name: name.map(str::to_owned),
        service_on: None,
    }
}

pub fn read_windows(runner: &dyn Runner, path: &Path) -> io::Result<NativeShare> {
    let args = ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT];
    let text = checked(runner.run("powershell.exe", &args))?;
    Ok(parse_windows(&text, &path.to_string_lossy()))
}

/// One share point of `sharing -l`.
#[derive(Default)]
struct Point<'a> {
    path: &'a str,
    name: &'a str,
    smb_name: Option<&'a str>,
    smb_shared: bool,
}

/// Top level lines describe the point; the `smb` block says whether it is offered over SMB.
fn parse_points(text: &str) -> Vec<Point<'_>> {
    let mut points: Vec<Point> = Vec::new();
    let mut block = "";
    for line in text.lines() {
        let nested = line.starts_with(char::is_whitespace);
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();
        if value == "{" {
            block = key;
            continue;
        }
        if !nested && key == "name" {
            points.push(Point {
                name: value,
                ..Point::default()
            });
            block = "";
            continue;
        }
        if let Some(point) = points.last_mut() {
            set_point(point, block, key, value);
        }
    }
    points
}

fn set_point<'a>(point: &mut Point<'a>, block: &str, key: &str, value: &'a str) {
    match (block, key) {
        ("", "path") => point.path = value,
        ("smb", "name") => point.smb_name = Some(value),
        ("smb", "shared") => point.smb_shared = value == "1",
        _ => {}
    }
}

fn mode_level(bits: u32) -> Level {
    match (bits & 4 != 0, bits & 2 != 0) {
        (true, true) => Level::ReadWrite,
        (true, false) => Level::Read,
        (false, true) => Level::Write,
        (false, false) => Level::NoAccess,
    }
}

/// File Sharing gives access by the folder's own owner, group and mode.
pub fn read_mac(
    runner: &dyn Runner,
    path: &Path,
    owner: Option<(&str, &str, u32)>,
) -> io::Result<NativeShare> {
    let text = checked(runner.run("sharing", &["-l"]))?;
    let points = parse_points(&text);
    let point = points
        .iter()
        .find(|p| p.smb_shared && Path::new(p.path) == path);
    let name = point.map(|p| p.smb_name.unwrap_or(p.name).to_owned());
    let access = owner.filter(|_| name.is_some()).map(|(user, group, mode)| {
        vec![
            (user.to_owned(), mode_level(mode >> 6)),
            (group.to_owned(), mode_level(mode >> 3)),
            ("Everyone".to_owned(), mode_level(mode)),
        ]
    });
    let service = runner.run("launchctl", &["print", "system/com.apple.smbd"]);
    Ok(NativeShare {
        name,
        access: access.unwrap_or_default(),
        service_on: service.ok().map(|o| o.ok),
    })
}

#[cfg(test)]
mod tests;
