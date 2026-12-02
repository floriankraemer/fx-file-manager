//! The message a second fx launch sends to the first: a version byte, the length of the folder in
//! bytes, the folder in the platform's native encoding. The first answers with one acknowledge byte.
//! An empty folder asks for the default start folder.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const VERSION: u8 = 1;
const ACK: u8 = 6;
/// Longer than any path the operating systems accept.
const MAX_FOLDER_BYTES: usize = 64 * 1024;

pub fn write_request(out: &mut impl Write, folder: Option<&Path>) -> io::Result<()> {
    let bytes = folder.map(encode).unwrap_or_default();
    let length = u32::try_from(bytes.len()).map_err(|_| invalid("folder too long"))?;
    out.write_all(&[VERSION])?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(&bytes)?;
    out.flush()
}

pub fn read_request(input: &mut impl Read) -> io::Result<Option<PathBuf>> {
    let mut version = [0u8; 1];
    input.read_exact(&mut version)?;
    if version[0] != VERSION {
        return Err(invalid("unsupported version"));
    }
    let mut length = [0u8; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_FOLDER_BYTES {
        return Err(invalid("folder too long"));
    }
    let mut bytes = vec![0u8; length];
    input.read_exact(&mut bytes)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    decode(bytes)
        .map(Some)
        .ok_or_else(|| invalid("malformed folder"))
}

pub fn write_ack(out: &mut impl Write) -> io::Result<()> {
    out.write_all(&[ACK])?;
    out.flush()
}

pub fn read_ack(input: &mut impl Read) -> io::Result<()> {
    let mut byte = [0u8; 1];
    input.read_exact(&mut byte)?;
    if byte[0] == ACK {
        return Ok(());
    }
    Err(invalid("not acknowledged"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(unix)]
fn encode(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn decode(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(windows)]
fn encode(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let units = path.as_os_str().encode_wide();
    units.flat_map(u16::to_le_bytes).collect()
}

#[cfg(windows)]
fn decode(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(PathBuf::from(std::ffi::OsString::from_wide(&units)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(folder: Option<&Path>) -> io::Result<Option<PathBuf>> {
        let mut wire = Vec::new();
        write_request(&mut wire, folder)?;
        read_request(&mut wire.as_slice())
    }

    #[test]
    fn a_folder_survives_the_wire() {
        let folder = Path::new("/tmp/ünï code");
        assert_eq!(roundtrip(Some(folder)).unwrap(), Some(folder.to_path_buf()));
    }

    #[test]
    fn no_folder_stays_none() {
        assert_eq!(roundtrip(None).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_not_utf8_survives_the_wire() {
        use std::os::unix::ffi::OsStrExt;
        let folder = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe"));
        assert_eq!(roundtrip(Some(folder)).unwrap(), Some(folder.to_path_buf()));
    }

    #[test]
    fn another_version_is_refused() {
        let wire = [VERSION + 1, 0, 0, 0, 0];
        let error = read_request(&mut wire.as_slice()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn an_oversized_length_is_refused_before_reading_it() {
        let mut wire = vec![VERSION];
        wire.extend_from_slice(&u32::MAX.to_le_bytes());
        let error = read_request(&mut wire.as_slice()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_cut_off_request_is_an_error() {
        let mut wire = Vec::new();
        write_request(&mut wire, Some(Path::new("/tmp"))).unwrap();
        wire.pop();
        assert!(read_request(&mut wire.as_slice()).is_err());
    }

    #[test]
    fn only_the_acknowledge_byte_acknowledges() {
        assert!(read_ack(&mut [ACK].as_slice()).is_ok());
        assert!(read_ack(&mut [0u8].as_slice()).is_err());
        assert!(read_ack(&mut [].as_slice()).is_err());
    }
}
