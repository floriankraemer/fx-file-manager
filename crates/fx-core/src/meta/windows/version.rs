//! The version resource of programs and libraries.

use super::{checked, narrow, wide};
use crate::meta::VersionInfo;
use crate::meta::winmeta::units_inside;
use std::path::Path;
use std::{mem, ptr, slice};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};

pub(super) fn has_resource(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("dll"))
}

/// The whole resource, in `u32` units for the alignment its queries need.
struct Block(Vec<u32>);

impl Block {
    fn load(path: &Path) -> Option<Self> {
        let path = wide(path);
        // SAFETY: `path` is NUL-terminated; the handle output is optional.
        let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut()) };
        if size == 0 {
            return None;
        }
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        // SAFETY: `data` is writable for at least `size` bytes.
        let ok = unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) };
        checked(ok).ok()?;
        Some(Self(data))
    }

    /// Where the value of `name` starts and how many units of `unit` bytes it has, all of them
    /// inside the block: the resource comes from the file and is not trusted.
    fn query(&self, name: &str, unit: usize) -> Option<(*const u8, usize)> {
        let name = wide(name);
        let (mut value, mut len) = (ptr::null_mut(), 0);
        // SAFETY: the block was filled by GetFileVersionInfoW and `name` is NUL-terminated.
        let ok =
            unsafe { VerQueryValueW(self.0.as_ptr().cast(), name.as_ptr(), &mut value, &mut len) };
        if ok == 0 {
            return None;
        }
        let value: *const u8 = value.cast_const().cast();
        let start = self.0.as_ptr().addr();
        let block = start..start + mem::size_of_val(self.0.as_slice());
        let len = units_inside(block, value.addr(), len as usize, unit)?;
        Some((value, len))
    }

    /// A string of the resource; its length counts UTF-16 units.
    fn text(&self, language: &str, key: &str) -> Option<String> {
        let name = format!("\\StringFileInfo\\{language}\\{key}");
        let (value, len) = self.query(&name, mem::size_of::<u16>())?;
        // SAFETY: the query returned `len` UTF-16 units inside the block, which outlives this.
        let units = unsafe { slice::from_raw_parts(value.cast::<u16>(), len) };
        Some(narrow(units)).filter(|text| !text.is_empty())
    }

    /// Language and code page of the first translation, as the string table names it.
    fn language(&self) -> Option<String> {
        let (value, len) = self.query("\\VarFileInfo\\Translation", 1)?;
        if len < 4 {
            return None;
        }
        // SAFETY: at least two `u16` are readable at the returned address.
        let pair = unsafe { value.cast::<[u16; 2]>().read_unaligned() };
        Some(format!("{:04x}{:04x}", pair[0], pair[1]))
    }

    fn file_version(&self) -> Option<String> {
        let (value, len) = self.query("\\", 1)?;
        if len < mem::size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        // SAFETY: the root value is a VS_FIXEDFILEINFO of at least this size.
        let info = unsafe { value.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
        let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(format!(
            "{}.{}.{}.{}",
            high >> 16,
            high & 0xffff,
            low >> 16,
            low & 0xffff
        ))
    }
}

pub(super) fn read(path: &Path) -> Option<VersionInfo> {
    let block = Block::load(path)?;
    let language = block.language();
    let text = |key| block.text(language.as_deref()?, key);
    Some(VersionInfo {
        product: text("ProductName"),
        version: block.file_version(),
        company: text("CompanyName"),
    })
}
