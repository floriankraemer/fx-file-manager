//! The path bar of a remote tab: a machine chip, then the folders of the path.

use super::Liveness;
use fx_core::{ProviderKind, RemoteLocation, ServerId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub location: RemoteLocation,
}

/// One crumb per folder of the path, outermost first. The root has none: the machine chip stands for it.
pub fn remote_breadcrumbs(location: &RemoteLocation) -> Vec<Crumb> {
    let mut at = location.path.clone();
    let mut crumbs = Vec::new();
    while let Some(parent) = at.parent() {
        let label = at.file_name().unwrap_or_default().to_owned();
        let place = RemoteLocation {
            path: at,
            ..location.clone()
        };
        crumbs.push(Crumb {
            label,
            location: place,
        });
        at = parent;
    }
    crumbs.reverse();
    crumbs
}

/// The chip in front of the breadcrumbs; its dropdown is the server menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineChip {
    pub server: ServerId,
    pub name: String,
    pub kind: ProviderKind,
    pub color: Option<String>,
    pub liveness: Liveness,
    pub saved: bool,
}
