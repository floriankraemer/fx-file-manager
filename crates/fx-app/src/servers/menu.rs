//! The server context menu, shared by the sidebar and the path bar's machine chip.

use super::Liveness;
use crate::t;
use fx_core::ProviderKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerAction {
    OpenInNewTab,
    OpenInOtherPane,
    OpenStartingFolder,
    OpenLastFolder,
    Edit,
    Test,
    OpenSshTerminal,
    Disconnect,
    /// Forgets a saved server; for an unsaved one it disconnects and closes its tabs.
    Remove,
}

impl ServerAction {
    pub fn label(self, saved: bool) -> &'static str {
        match self {
            Self::OpenInNewTab => t("servers.menu.open_new_tab"),
            Self::OpenInOtherPane => t("servers.menu.open_other_pane"),
            Self::OpenStartingFolder => t("servers.menu.open_starting"),
            Self::OpenLastFolder => t("servers.menu.open_last"),
            Self::Edit => t("servers.menu.edit"),
            Self::Test => t("servers.menu.test"),
            Self::OpenSshTerminal => t("servers.menu.ssh_terminal"),
            Self::Disconnect => t("servers.menu.disconnect"),
            Self::Remove if saved => t("servers.menu.remove_saved"),
            Self::Remove => t("servers.menu.remove_unsaved"),
        }
    }

    /// Drawn in the error colour.
    pub fn destructive(self) -> bool {
        self == Self::Remove
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerMenuEntry {
    Item { action: ServerAction, enabled: bool },
    Separator,
}

#[derive(Clone, Copy, Debug)]
pub struct ServerMenuContext {
    pub saved: bool,
    pub kind: ProviderKind,
    pub liveness: Liveness,
    pub has_panes: bool,
    pub has_last_folder: bool,
}

/// Items in menu order with separators between the non-empty groups.
pub fn server_menu(c: &ServerMenuContext) -> Vec<ServerMenuEntry> {
    use ServerAction::*;
    let item = |action, enabled| ServerMenuEntry::Item { action, enabled };
    let open = [
        Some(item(OpenInNewTab, true)),
        c.has_panes.then(|| item(OpenInOtherPane, true)),
        Some(item(OpenStartingFolder, true)),
        Some(item(OpenLastFolder, c.has_last_folder)),
    ];
    let manage = [
        c.saved.then(|| item(Edit, true)),
        Some(item(Test, true)),
        (c.kind == ProviderKind::Sftp).then(|| item(OpenSshTerminal, true)),
    ];
    let end = [
        Some(item(Disconnect, c.liveness != Liveness::Idle)),
        Some(item(Remove, true)),
    ];
    let groups = [open.as_slice(), manage.as_slice(), end.as_slice()];
    let mut out = Vec::new();
    for group in groups {
        if !out.is_empty() {
            out.push(ServerMenuEntry::Separator);
        }
        out.extend(group.iter().flatten().copied());
    }
    out
}
