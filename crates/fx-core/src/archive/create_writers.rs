//! The zip and tar sides of creating an archive.

use super::create_walk::Found;
use super::format::Format;
use super::time;
use flate2::Compression;
use flate2::write::GzEncoder;
use std::fs::{self, File, Metadata};
use std::io::{self, BufWriter, Read, Write};
use std::time::SystemTime;
use zip::write::{FileOptions, FullFileOptions};
use zip::{CompressionMethod, DateTime, ZIP64_BYTES_THR, ZipWriter};

/// Extra-field id of the Info-ZIP extended timestamp.
const EXTENDED_TIMESTAMP: u16 = 0x5455;
/// Deflate can grow data slightly, so zip64 headers start a little below the 4 GiB line.
const ZIP64_MARGIN: u64 = 1 << 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Store,
    Fast,
    #[default]
    Normal,
    Best,
}

impl Level {
    fn deflate(self) -> u32 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 6,
            Self::Best => 9,
        }
    }

    /// Zstandard has no "store"; its fastest negative level comes closest.
    fn zstd(self) -> i32 {
        match self {
            Self::Store => -7,
            Self::Fast => 1,
            Self::Normal => 3,
            Self::Best => 19,
        }
    }
}

pub(super) trait ArchiveWriter {
    fn dir(&mut self, entry: &Found) -> io::Result<()>;
    fn symlink(&mut self, entry: &Found) -> io::Result<()>;
    /// `content` yields exactly the size in the entry's metadata, or more for a growing file.
    fn file(&mut self, entry: &Found, content: &mut dyn Read) -> io::Result<()>;
    /// Writes the trailer and flushes everything to the file.
    fn finish(self: Box<Self>) -> io::Result<File>;
}

pub(super) fn writer(
    format: Format,
    level: Level,
    file: File,
) -> io::Result<Box<dyn ArchiveWriter>> {
    let sink = match format {
        Format::Zip => {
            return Ok(Box::new(Zip {
                zip: ZipWriter::new(file),
                level,
            }));
        }
        Format::Tar => Sink::Plain(BufWriter::new(file)),
        Format::TarGz => Sink::Gz(GzEncoder::new(file, Compression::new(level.deflate()))),
        Format::TarZst => Sink::Zst(zstd::Encoder::new(file, level.zstd())?),
    };
    Ok(Box::new(Tar(tar::Builder::new(sink))))
}

/// A file name that cannot be stored must fail loudly rather than be mangled.
fn utf8(path: &std::path::Path) -> io::Result<String> {
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "name is not valid Unicode"))?;
    Ok(if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    })
}

#[cfg(unix)]
fn mode(meta: &Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777
}

#[cfg(not(unix))]
fn mode(meta: &Metadata) -> u32 {
    match (meta.is_dir(), meta.permissions().readonly()) {
        (true, _) => 0o755,
        (false, true) => 0o444,
        (false, false) => 0o644,
    }
}

fn mtime(meta: &Metadata) -> SystemTime {
    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)
}

struct Zip {
    zip: ZipWriter<File>,
    level: Level,
}

impl Zip {
    fn options(&self, meta: &Metadata) -> io::Result<FullFileOptions<'static, 'static>> {
        let method = match self.level {
            Level::Store => CompressionMethod::Stored,
            _ => CompressionMethod::Deflated,
        };
        let level = (self.level != Level::Store).then(|| i64::from(self.level.deflate()));
        let modified = mtime(meta);
        let (y, mo, d, h, mi, s) = time::to_civil(modified);
        let mut options: FullFileOptions = FileOptions::default()
            .compression_method(method)
            .compression_level(level)
            .unix_permissions(mode(meta))
            .large_file(meta.len() >= ZIP64_BYTES_THR - ZIP64_MARGIN)
            .last_modified_time(
                DateTime::from_date_and_time(y, mo, d, h, mi, s)
                    .unwrap_or_else(|_| DateTime::default()),
            );
        if let Ok(secs) = u32::try_from(time::unix_secs(modified)) {
            let mut field = [1; 5];
            field[1..].copy_from_slice(&secs.to_le_bytes());
            options.add_extra_field(EXTENDED_TIMESTAMP, field, false)?;
        }
        Ok(options)
    }
}

impl ArchiveWriter for Zip {
    fn dir(&mut self, entry: &Found) -> io::Result<()> {
        let options = self.options(&entry.meta)?;
        Ok(self.zip.add_directory(utf8(&entry.name)?, options)?)
    }

    fn symlink(&mut self, entry: &Found) -> io::Result<()> {
        let options = self.options(&entry.meta)?;
        let target = utf8(&fs::read_link(&entry.path)?)?;
        Ok(self.zip.add_symlink(utf8(&entry.name)?, target, options)?)
    }

    fn file(&mut self, entry: &Found, content: &mut dyn Read) -> io::Result<()> {
        let options = self.options(&entry.meta)?;
        self.zip.start_file(utf8(&entry.name)?, options)?;
        io::copy(content, &mut self.zip)?;
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<File> {
        Ok(self.zip.finish()?)
    }
}

enum Sink {
    Plain(BufWriter<File>),
    Gz(GzEncoder<File>),
    Zst(zstd::Encoder<'static, File>),
}

impl Sink {
    fn finish(self) -> io::Result<File> {
        match self {
            Self::Plain(w) => w.into_inner().map_err(io::IntoInnerError::into_error),
            Self::Gz(w) => w.finish(),
            Self::Zst(w) => w.finish(),
        }
    }

    fn writer(&mut self) -> &mut dyn Write {
        match self {
            Self::Plain(w) => w,
            Self::Gz(w) => w,
            Self::Zst(w) => w,
        }
    }
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer().flush()
    }
}

struct Tar(tar::Builder<Sink>);

fn header(meta: &Metadata, kind: tar::EntryType, size: u64) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(kind);
    header.set_size(size);
    header.set_mode(mode(meta));
    header.set_mtime(time::unix_secs(mtime(meta)));
    header
}

impl ArchiveWriter for Tar {
    fn dir(&mut self, entry: &Found) -> io::Result<()> {
        let mut header = header(&entry.meta, tar::EntryType::Directory, 0);
        // The trailing slash marks a folder for readers that ignore the type.
        let name = entry.name.join("");
        self.0.append_data(&mut header, name, io::empty())
    }

    fn symlink(&mut self, entry: &Found) -> io::Result<()> {
        let mut header = header(&entry.meta, tar::EntryType::Symlink, 0);
        let target = fs::read_link(&entry.path)?;
        self.0.append_link(&mut header, &entry.name, target)
    }

    fn file(&mut self, entry: &Found, content: &mut dyn Read) -> io::Result<()> {
        let size = entry.meta.len();
        let mut header = header(&entry.meta, tar::EntryType::Regular, size);
        let mut exact = Exact {
            inner: content,
            left: size,
        };
        self.0.append_data(&mut header, &entry.name, &mut exact)
    }

    fn finish(self: Box<Self>) -> io::Result<File> {
        self.0.into_inner()?.finish()
    }
}

/// Exactly `left` bytes: a tar header promises the size, so a shrinking file must fail.
struct Exact<'a> {
    inner: &'a mut dyn Read,
    left: u64,
}

impl Read for Exact<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let max = usize::try_from(self.left).map_or(buf.len(), |left| left.min(buf.len()));
        if max == 0 {
            return Ok(0);
        }
        let n = self.inner.read(&mut buf[..max])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the file shrank while it was being read",
            ));
        }
        self.left -= n as u64;
        Ok(n)
    }
}
