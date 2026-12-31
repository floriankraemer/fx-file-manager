//! Where the system tools fx starts live. Windows looks for a bare name in the folder of the
//! running program first, so whoever can write there could stand in for the tool.

use std::io;
use std::path::PathBuf;

/// The path to start the system tool `name` by. Linux keeps no common place for tools and searches
/// `PATH` only, so the name stays as it is there. Elsewhere an unlisted tool is not found.
pub fn system_program(name: &str) -> io::Result<PathBuf> {
    #[cfg(windows)]
    return windows_tool(name, &system_directory()?).ok_or_else(|| io::ErrorKind::NotFound.into());
    #[cfg(target_os = "macos")]
    return mac_tool(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::ErrorKind::NotFound.into());
    #[cfg(not(any(windows, target_os = "macos")))]
    Ok(name.into())
}

#[cfg(any(windows, test))]
fn windows_tool(name: &str, system: &std::path::Path) -> Option<PathBuf> {
    match name {
        "powershell.exe" => Some(system.join("WindowsPowerShell").join("v1.0").join(name)),
        "cmd.exe" | "control.exe" => Some(system.join(name)),
        "explorer" => Some(system.parent()?.join("explorer.exe")),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", test))]
fn mac_tool(name: &str) -> Option<&'static str> {
    match name {
        "open" => Some("/usr/bin/open"),
        "osascript" => Some("/usr/bin/osascript"),
        "sharing" => Some("/usr/sbin/sharing"),
        "scutil" => Some("/usr/sbin/scutil"),
        "launchctl" => Some("/bin/launchctl"),
        "diskutil" => Some("/usr/sbin/diskutil"),
        "umount" => Some("/sbin/umount"),
        _ => None,
    }
}

#[cfg(windows)]
fn system_directory() -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buffer = [0u16; 261];
    // SAFETY: `buffer` holds the length passed.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    // Zero is a failure; a length beyond the buffer is the size it would have needed.
    let written = buffer.get(..len).filter(|written| !written.is_empty());
    let written = written.ok_or_else(io::Error::last_os_error)?;
    Ok(std::ffi::OsString::from_wide(written).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn windows_tools_come_from_the_windows_folders() {
        let system = Path::new("/windows/System32");
        let shell = system.join("WindowsPowerShell/v1.0/powershell.exe");
        assert_eq!(windows_tool("powershell.exe", system), Some(shell));
        let control = system.join("control.exe");
        assert_eq!(windows_tool("control.exe", system), Some(control));
        let explorer = Path::new("/windows/explorer.exe").to_path_buf();
        assert_eq!(windows_tool("explorer", system), Some(explorer));
    }

    #[test]
    fn mac_tools_are_absolute() {
        for name in ["open", "osascript", "sharing", "scutil", "launchctl"] {
            let path = mac_tool(name).unwrap();
            assert!(path.starts_with('/') && path.ends_with(name), "{path}");
        }
    }

    #[test]
    fn unlisted_tools_have_no_place() {
        assert_eq!(windows_tool("net", Path::new("/windows/System32")), None);
        assert_eq!(mac_tool("powershell.exe"), None);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn a_tool_is_searched_on_the_path_where_there_is_no_common_place() {
        assert_eq!(system_program("net").unwrap(), PathBuf::from("net"));
    }
}
