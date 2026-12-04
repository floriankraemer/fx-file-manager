//! Sync-provider placeholders (OneDrive, Dropbox, Drive for desktop) as Windows reports them in file attributes.

/// Whether the bytes of a placeholder file are on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudStatus {
    /// Opening the file downloads it.
    OnlineOnly,
    /// Downloaded, and the provider may free the space again.
    Local,
    /// Downloaded and kept by the user's choice.
    AlwaysKeep,
}

/// The pin request behind "Always keep on this device" and "Free up space".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudPin {
    Keep,
    FreeUp,
}

#[cfg(test)]
mod tests;

const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_PINNED: u32 = 0x0008_0000;
const FILE_ATTRIBUTE_UNPINNED: u32 = 0x0010_0000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

const NOT_DOWNLOADED: u32 =
    FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
const PIN_BITS: u32 = FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_UNPINNED;

/// The status of a file from its attributes; `None` for plain files and for folders.
/// A downloaded placeholder the user never pinned looks like a plain file here, so the list shows
/// `None` as local once any sibling is a placeholder.
pub fn status_from_attributes(attributes: u32, is_file: bool) -> Option<CloudStatus> {
    if !is_file {
        return None;
    }
    if attributes & NOT_DOWNLOADED != 0 {
        return Some(CloudStatus::OnlineOnly);
    }
    if attributes & FILE_ATTRIBUTE_PINNED != 0 {
        return Some(CloudStatus::AlwaysKeep);
    }
    (attributes & FILE_ATTRIBUTE_UNPINNED != 0).then_some(CloudStatus::Local)
}

/// `attributes` with the pin bits of `pin`; the two bits exclude each other.
pub fn pinned_attributes(attributes: u32, pin: CloudPin) -> u32 {
    let bit = match pin {
        CloudPin::Keep => FILE_ATTRIBUTE_PINNED,
        CloudPin::FreeUp => FILE_ATTRIBUTE_UNPINNED,
    };
    (attributes & !PIN_BITS) | bit
}
