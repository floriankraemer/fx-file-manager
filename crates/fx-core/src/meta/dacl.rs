//! A Windows access control list as bytes in, edits applied, bytes out. Pure, so it is tested on every host.

use std::fmt;

const ALLOW: u8 = 0;
const DENY: u8 = 1;
/// ACE types from here to `OBJECT_LAST` carry object GUIDs and need the directory-service revision.
const OBJECT_FIRST: u8 = 5;
const OBJECT_LAST: u8 = 8;

const OBJECT_INHERIT: u8 = 0x01;
const CONTAINER_INHERIT: u8 = 0x02;
const INHERIT_ONLY: u8 = 0x08;
const INHERITED: u8 = 0x10;

const ACL_REVISION: u8 = 2;
const ACL_HEADER: usize = 8;
const ACE_HEADER: usize = 4;
/// Header and mask; the SID follows.
const SIMPLE_ACE: usize = 8;
const SID_HEADER: usize = 8;

const SYNCHRONIZE: u32 = 0x0010_0000;
const FULL: u32 = 0x001F_01FF;
const MODIFY: u32 = 0x0013_01BF;
const READ_EXECUTE: u32 = 0x0012_00A9;
const READ: u32 = 0x0012_0089;
const WRITE: u32 = 0x0010_0116;
const GENERIC: [(u32, u32); 4] = [
    (0x8000_0000, READ),
    (0x4000_0000, 0x0012_0116),
    (0x2000_0000, 0x0012_00A0),
    (0x1000_0000, FULL),
];

/// A security identifier in its binary form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sid(Vec<u8>);

impl Sid {
    /// `None` unless `bytes` begin with a whole SID; what follows it is dropped.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let count = usize::from(*bytes.get(1)?);
        let sid = bytes.get(..SID_HEADER + 4 * count)?;
        Some(Self(sid.to_vec()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// `S-1-5-32-544`.
impl fmt::Display for Sid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let authority = self.0[2..SID_HEADER]
            .iter()
            .fold(0u64, |sum, &b| (sum << 8) | u64::from(b));
        write!(f, "S-{}-{authority}", self.0[0])?;
        let (parts, _) = self.0[SID_HEADER..].as_chunks::<4>();
        parts
            .iter()
            .try_for_each(|&p| write!(f, "-{}", u32::from_le_bytes(p)))
    }
}

/// The basic rights the Windows dialog offers for a file or folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    Full,
    Modify,
    ReadExecute,
    Read,
    Write,
}

impl Right {
    pub const ALL: [Self; 5] = [
        Self::Full,
        Self::Modify,
        Self::ReadExecute,
        Self::Read,
        Self::Write,
    ];

    /// The bits that make up the right. A refusal leaves `SYNCHRONIZE` alone, as Windows does.
    fn mask(self, allow: bool) -> u32 {
        let mask = match self {
            Self::Full => return FULL,
            Self::Modify => MODIFY,
            Self::ReadExecute => READ_EXECUTE,
            Self::Read => READ,
            Self::Write => WRITE,
        };
        if allow { mask } else { mask & !SYNCHRONIZE }
    }

    /// The bits that unchecking takes away: what the right adds over the next smaller one.
    fn cleared(self) -> u32 {
        match self {
            Self::Full => FULL & !MODIFY,
            Self::Modify => MODIFY & !(READ_EXECUTE | WRITE),
            Self::ReadExecute => READ_EXECUTE & !READ,
            Self::Read => READ & !SYNCHRONIZE,
            Self::Write => WRITE & !SYNCHRONIZE,
        }
    }

    pub fn is_in(self, mask: u32, allow: bool) -> bool {
        mask & self.mask(allow) == self.mask(allow)
    }
}

/// Generic bits spelled out as the file rights they stand for.
fn expand(mask: u32) -> u32 {
    GENERIC
        .iter()
        .fold(mask, |mask, &(generic, specific)| match mask & generic {
            0 => mask,
            _ => (mask & !generic) | specific,
        })
}

/// One entry, kept as the system wrote it so that kinds fx does not edit survive unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ace(Vec<u8>);

impl Ace {
    fn new(allow: bool, flags: u8, mask: u32, sid: &Sid) -> Self {
        let size = (SIMPLE_ACE + sid.0.len()) as u16;
        let mut bytes = vec![if allow { ALLOW } else { DENY }, flags];
        bytes.extend(size.to_le_bytes());
        bytes.extend(mask.to_le_bytes());
        bytes.extend(&sid.0);
        Self(bytes)
    }

    /// Plain allow and deny entries are the ones fx reads and edits.
    fn is_simple(&self) -> bool {
        self.0[0] <= DENY
    }

    pub fn allows(&self) -> bool {
        self.0[0] == ALLOW
    }

    fn flags(&self) -> u8 {
        self.0[1]
    }

    pub fn is_inherited(&self) -> bool {
        self.flags() & INHERITED != 0
    }

    fn applies_here(&self) -> bool {
        self.flags() & INHERIT_ONLY == 0
    }

    fn mask(&self) -> u32 {
        u32::from_le_bytes([self.0[4], self.0[5], self.0[6], self.0[7]])
    }

    fn set_mask(&mut self, mask: u32) {
        self.0[4..SIMPLE_ACE].copy_from_slice(&mask.to_le_bytes());
    }

    /// The account of a plain entry.
    pub fn sid(&self) -> Option<Sid> {
        Sid::from_bytes(self.0.get(SIMPLE_ACE..)?).filter(|_| self.is_simple())
    }

    fn names(&self, sid: &Sid) -> bool {
        self.is_simple() && self.0[SIMPLE_ACE..].starts_with(&sid.0)
    }

    /// An entry of the object itself that a box of `sid` stands for.
    fn is_own(&self, sid: &Sid, allow: bool) -> bool {
        self.names(sid) && self.allows() == allow && !self.is_inherited() && self.applies_here()
    }
}

/// What an account has through the entries of the object itself and through inherited ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Granted {
    pub own: u32,
    pub inherited: u32,
}

impl Granted {
    pub fn all(self) -> u32 {
        self.own | self.inherited
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dacl {
    revision: u8,
    pub aces: Vec<Ace>,
}

impl Default for Dacl {
    /// No entries: nobody has access, or, unprotected, only what is inherited.
    fn default() -> Self {
        Self {
            revision: ACL_REVISION,
            aces: Vec::new(),
        }
    }
}

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    let pair = bytes.get(at..at + 2)?;
    Some(usize::from(u16::from_le_bytes([pair[0], pair[1]])))
}

/// The entry at the start of `bytes`; `None` when its size or SID does not fit.
fn parse_ace(bytes: &[u8]) -> Option<Ace> {
    let size = word(bytes, 2)?;
    let ace = Ace(bytes.get(..size)?.to_vec());
    if size < ACE_HEADER {
        return None;
    }
    let whole = !ace.is_simple() || Sid::from_bytes(ace.0.get(SIMPLE_ACE..)?).is_some();
    whole.then_some(ace)
}

impl Dacl {
    /// Reads the binary `ACL` structure; `None` when it is malformed.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let size = word(bytes, 2)?;
        let count = word(bytes, 4)?;
        let mut rest = bytes.get(ACL_HEADER..size)?;
        let mut aces = Vec::new();
        for _ in 0..count {
            let ace = parse_ace(rest)?;
            rest = &rest[ace.0.len()..];
            aces.push(ace);
        }
        Some(Self {
            revision: bytes[0],
            aces,
        })
    }

    /// The binary `ACL` structure; `None` when it would exceed its 16-bit size.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let body: usize = self.aces.iter().map(|ace| ace.0.len()).sum();
        let size = u16::try_from((ACL_HEADER + body).next_multiple_of(4)).ok()?;
        let object = |ace: &Ace| (OBJECT_FIRST..=OBJECT_LAST).contains(&ace.0[0]);
        let revision = match self.aces.iter().any(object) {
            true => self.revision.max(4),
            false => self.revision,
        };
        let mut bytes = vec![revision, 0];
        bytes.extend(size.to_le_bytes());
        bytes.extend(u16::try_from(self.aces.len()).ok()?.to_le_bytes());
        bytes.extend([0, 0]);
        self.aces.iter().for_each(|ace| bytes.extend(&ace.0));
        bytes.resize(usize::from(size), 0);
        Some(bytes)
    }

    /// The accounts with a plain entry, in the order first met.
    pub fn accounts(&self) -> Vec<Sid> {
        let mut found = Vec::new();
        for sid in self.aces.iter().filter_map(Ace::sid) {
            if !found.contains(&sid) {
                found.push(sid);
            }
        }
        found
    }

    /// What the plain entries of one type give or refuse `sid` on the object itself.
    pub fn granted(&self, sid: &Sid, allow: bool) -> Granted {
        let relevant = |ace: &&Ace| ace.names(sid) && ace.allows() == allow && ace.applies_here();
        let mut granted = Granted::default();
        for ace in self.aces.iter().filter(relevant) {
            let side = match ace.is_inherited() {
                true => &mut granted.inherited,
                false => &mut granted.own,
            };
            *side |= expand(ace.mask());
        }
        granted
    }

    /// Whether `sid` has entries that can be removed here.
    pub fn has_own_entry(&self, sid: &Sid) -> bool {
        self.aces
            .iter()
            .any(|ace| ace.names(sid) && !ace.is_inherited())
    }

    /// Whether files and folders inside would both be allowed something.
    pub fn hands_down_access(&self) -> bool {
        let passes = |flag| {
            let mut allowing = self.aces.iter().filter(|ace| ace.0[0] == ALLOW);
            allowing.any(|ace| ace.flags() & flag != 0)
        };
        passes(OBJECT_INHERIT) && passes(CONTAINER_INHERIT)
    }

    /// Changes an entry only when the box does not already show what is asked.
    fn grant(&mut self, sid: &Sid, allow: bool, right: Right, on: bool, folder: bool) {
        let granted = self.granted(sid, allow);
        if on && !right.is_in(granted.all(), allow) {
            self.add_right(sid, allow, right, folder);
        } else if !on && right.is_in(granted.own, allow) {
            self.take_right(sid, allow, right);
        }
    }

    /// Existing entries are never reordered. A new refusal goes first, a new permission
    /// after the other explicit entries, which is the canonical order.
    fn add_right(&mut self, sid: &Sid, allow: bool, right: Right, folder: bool) {
        let mask = right.mask(allow);
        if let Some(ace) = self.aces.iter_mut().find(|ace| ace.is_own(sid, allow)) {
            ace.set_mask(expand(ace.mask()) | mask);
            return;
        }
        let flags = match folder {
            true => OBJECT_INHERIT | CONTAINER_INHERIT,
            false => 0,
        };
        let end = self.aces.iter().position(Ace::is_inherited);
        let at = match allow {
            true => end.unwrap_or(self.aces.len()),
            false => 0,
        };
        self.aces.insert(at, Ace::new(allow, flags, mask, sid));
    }

    fn take_right(&mut self, sid: &Sid, allow: bool, right: Right) {
        for ace in self.aces.iter_mut().filter(|ace| ace.is_own(sid, allow)) {
            ace.set_mask(expand(ace.mask()) & !right.cleared());
        }
        self.aces
            .retain(|ace| !ace.is_own(sid, allow) || ace.mask() & !SYNCHRONIZE != 0);
    }
}

/// One thing the user changed. The same edits are replayed on the list of every selected entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DaclEdit {
    Grant {
        sid: Sid,
        allow: bool,
        right: Right,
        on: bool,
    },
    /// A new account starts with read and execute.
    Add(Sid),
    /// Drops the entries of the account; inherited ones stay.
    Remove(Sid),
}

impl DaclEdit {
    pub fn sid(&self) -> &Sid {
        match self {
            Self::Grant { sid, .. } | Self::Add(sid) | Self::Remove(sid) => sid,
        }
    }

    fn apply(&self, dacl: &mut Dacl, folder: bool) {
        match self {
            Self::Grant {
                sid,
                allow,
                right,
                on,
            } => dacl.grant(sid, *allow, *right, *on, folder),
            Self::Add(sid) if !dacl.aces.iter().any(|ace| ace.names(sid)) => {
                dacl.add_right(sid, true, Right::ReadExecute, folder);
            }
            Self::Add(_) => {}
            Self::Remove(sid) => dacl
                .aces
                .retain(|ace| !ace.names(sid) || ace.is_inherited()),
        }
    }
}

/// `dacl` as it would be after the edits. New entries of a folder are handed down to its content.
pub fn plan(dacl: &Dacl, edits: &[DaclEdit], folder: bool) -> Dacl {
    let mut planned = dacl.clone();
    edits
        .iter()
        .for_each(|edit| edit.apply(&mut planned, folder));
    planned
}

#[cfg(test)]
mod tests;
