//! Named, colored groups of adjacent tabs, as in Firefox.

/// The nine colors a group can have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupColor {
    Blue,
    Purple,
    Cyan,
    Orange,
    Yellow,
    Pink,
    Green,
    #[default]
    Gray,
    Red,
}

impl GroupColor {
    pub const ALL: [Self; 9] = [
        Self::Blue,
        Self::Purple,
        Self::Cyan,
        Self::Orange,
        Self::Yellow,
        Self::Pink,
        Self::Green,
        Self::Gray,
        Self::Red,
    ];
}

/// An open group. Its members are the tabs naming its id; they are adjacent and there is at least one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabGroup {
    /// Unique across windows and never reused.
    pub id: u64,
    pub name: String,
    pub color: GroupColor,
    pub collapsed: bool,
}
