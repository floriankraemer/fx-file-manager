use serde::{Deserialize, Serialize};

/// Sidebar section a place belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaceGroup {
    /// Home and its standard folders.
    Places,
    /// Folders the user pinned; they stay listed when the folder is missing.
    Bookmarks,
    /// Saved servers and the remote servers connected right now.
    Servers,
    /// Filesystem roots, local and removable volumes, optical drives and phones.
    #[serde(alias = "drives")]
    Devices,
    /// Mapped network drives.
    Network,
    /// Installed WSL distributions.
    Wsl,
}

impl PlaceGroup {
    pub const ALL: [PlaceGroup; 6] = [
        PlaceGroup::Places,
        PlaceGroup::Bookmarks,
        PlaceGroup::Servers,
        PlaceGroup::Devices,
        PlaceGroup::Network,
        PlaceGroup::Wsl,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Places => crate::t("places.places"),
            Self::Bookmarks => crate::t("places.bookmarks"),
            Self::Servers => crate::t("places.servers"),
            Self::Devices => crate::t("places.devices"),
            Self::Network => crate::t("places.network"),
            Self::Wsl => crate::t("places.wsl"),
        }
    }
}
