//! The confirmation for deleting on a server: permanent unless the server has a trash.

use crate::{Caps, t, tn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDeletePrompt {
    pub title: String,
    /// Shown in an error box; only when the items cannot be recovered.
    pub warning: Option<String>,
    pub confirm: &'static str,
    /// The confirm button is drawn in the error colour.
    pub permanent: bool,
}

pub fn remote_delete_prompt(caps: Caps, server: &str, count: usize) -> RemoteDeletePrompt {
    let n = count as u64;
    if caps.trash {
        return RemoteDeletePrompt {
            title: tn("servers.delete.trash_title", n, &[]),
            warning: None,
            confirm: t("servers.delete.trash_confirm"),
            permanent: false,
        };
    }
    RemoteDeletePrompt {
        title: tn("servers.delete.permanent_title", n, &[]),
        warning: Some(tn("servers.delete.no_trash", n, &[("server", server)])),
        confirm: t("button.delete_permanently"),
        permanent: true,
    }
}
