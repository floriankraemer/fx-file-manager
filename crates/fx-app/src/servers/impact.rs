//! What disconnecting a server interrupts, shown before it happens.

use crate::transfers::{TransferInfo, TransferState};
use crate::{format_number, format_size, tn, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct TransferImpact {
    pub id: u64,
    pub label: String,
    pub done: u64,
    pub total: u64,
    /// Progress counts files because the byte total is not known yet.
    pub in_files: bool,
}

impl TransferImpact {
    fn of(info: &TransferInfo) -> Self {
        let snapshot = info.snapshot.as_ref();
        let in_files = snapshot.is_some_and(|s| !s.bytes_complete || s.bytes_total == 0);
        let pick = |bytes: u64, files: u64| if in_files { files } else { bytes };
        Self {
            id: info.id,
            label: info.label.clone(),
            done: snapshot.map_or(0, |s| pick(s.bytes_done, s.files_done)),
            total: snapshot.map_or(0, |s| pick(s.bytes_total, s.files_total)),
            in_files,
        }
    }

    /// 0 to 1, for the progress bar.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32
    }

    /// "496 MB of 1.6 GB" or "812 of 1,240 files"; empty while the transfer waits.
    pub fn progress_text(&self) -> String {
        if self.total == 0 {
            return String::new();
        }
        if self.in_files {
            let (done, total) = (format_number(self.done), format_number(self.total));
            return tr(
                "servers.disconnect.progress_files",
                &[("done", &done), ("total", &total)],
            );
        }
        let (done, total) = (format_size(self.done), format_size(self.total));
        tr(
            "servers.disconnect.progress_bytes",
            &[("done", &done), ("total", &total)],
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisconnectImpact {
    pub transfers: Vec<TransferImpact>,
    /// Tabs in every window that show the server.
    pub tabs: usize,
}

impl DisconnectImpact {
    /// Disconnecting is immediate unless a transfer runs or another tab shares the connection.
    pub fn needs_confirm(&self) -> bool {
        !self.transfers.is_empty() || self.tabs > 1
    }

    pub fn stops_transfers(&self) -> bool {
        !self.transfers.is_empty()
    }

    /// "This connection is used by 2 transfers and 3 tabs."
    pub fn summary(&self) -> String {
        let count = |key: &'static str, n: usize| (n > 0).then(|| tn(key, n as u64, &[]));
        let parts = [
            count("servers.disconnect.transfers", self.transfers.len()),
            count("servers.disconnect.tabs", self.tabs),
        ];
        let mut parts = parts.into_iter().flatten();
        let what = match (parts.next(), parts.next()) {
            (Some(first), Some(second)) => tr(
                "servers.disconnect.and",
                &[("first", &first), ("second", &second)],
            ),
            (Some(only), None) => only,
            _ => String::new(),
        };
        tr("servers.disconnect.used_by", &[("what", &what)])
    }
}

/// `transfers` are the unfinished transfers on the server.
pub fn disconnect_impact(transfers: &[TransferInfo], tabs: usize) -> DisconnectImpact {
    let live = transfers
        .iter()
        .filter(|info| info.state != TransferState::Finished);
    DisconnectImpact {
        transfers: live.map(TransferImpact::of).collect(),
        tabs,
    }
}
