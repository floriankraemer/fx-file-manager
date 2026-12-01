//! Just enough of Apple's binary property list to read the string arrays Finder keeps in attributes.

/// Far more than any list of tags or origins; bounds what repeated references could expand to.
const MAX_STRINGS: usize = 100;
const MAGIC: &[u8] = b"bplist00";
const TRAILER: usize = 32;
const ASCII: u8 = 0x5;
const UTF16: u8 = 0x6;
const ARRAY: u8 = 0xA;

struct Doc<'a> {
    data: &'a [u8],
    offset_size: usize,
    ref_size: usize,
    table: usize,
}

/// One object: its type, its element count and where its content starts.
struct Object {
    kind: u8,
    count: usize,
    at: usize,
}

fn int(bytes: &[u8]) -> Option<usize> {
    if !(1..=8).contains(&bytes.len()) {
        return None;
    }
    let value = bytes.iter().fold(0u64, |all, &b| all << 8 | u64::from(b));
    usize::try_from(value).ok()
}

impl Doc<'_> {
    fn bytes(&self, at: usize, len: usize) -> Option<&[u8]> {
        self.data.get(at..at.checked_add(len)?)
    }

    /// Entry `index` of a run of `size` byte integers starting at `base`.
    fn entry(&self, base: usize, index: usize, size: usize) -> Option<usize> {
        let at = base.checked_add(index.checked_mul(size)?)?;
        int(self.bytes(at, size)?)
    }

    fn object(&self, index: usize) -> Option<Object> {
        let offset = self.entry(self.table, index, self.offset_size)?;
        let marker = *self.data.get(offset)?;
        let (kind, low) = (marker >> 4, marker & 0xF);
        let at = offset.checked_add(1)?;
        if low != 0xF {
            let count = usize::from(low);
            return Some(Object { kind, count, at });
        }
        // Longer counts follow as an integer object.
        let size_marker = *self.data.get(at)?;
        if size_marker >> 4 != 0x1 {
            return None;
        }
        let size = 1 << (size_marker & 0xF).min(4);
        let from = at.checked_add(1)?;
        let count = int(self.bytes(from, size)?)?;
        Some(Object {
            kind,
            count,
            at: from + size,
        })
    }

    fn string(&self, index: usize) -> Option<String> {
        let Object { kind, count, at } = self.object(index)?;
        match kind {
            ASCII => Some(String::from_utf8_lossy(self.bytes(at, count)?).into_owned()),
            UTF16 => {
                let bytes = self.bytes(at, count.checked_mul(2)?)?;
                let units = bytes.as_chunks::<2>().0.iter();
                let units: Vec<u16> = units.map(|&pair| u16::from_be_bytes(pair)).collect();
                Some(String::from_utf16_lossy(&units))
            }
            _ => None,
        }
    }
}

/// The strings of a list whose top object is an array of strings; `None` for anything else.
pub(super) fn string_array(data: &[u8]) -> Option<Vec<String>> {
    if !data.starts_with(MAGIC) || data.len() < MAGIC.len() + TRAILER {
        return None;
    }
    let trailer = &data[data.len() - TRAILER..];
    let doc = Doc {
        data,
        offset_size: usize::from(trailer[6]),
        ref_size: usize::from(trailer[7]),
        table: int(&trailer[24..32])?,
    };
    let array = doc.object(int(&trailer[16..24])?)?;
    if array.kind != ARRAY || array.count > MAX_STRINGS {
        return None;
    }
    (0..array.count)
        .map(|i| doc.string(doc.entry(array.at, i, doc.ref_size)?))
        .collect()
}

#[cfg(test)]
pub(super) mod tests;
