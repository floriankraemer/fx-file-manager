//! How many files may be in flight without any file system running out of streams.

use super::RemoteItem;
use super::endpoint::Endpoint;
use crate::ServerId;
use std::collections::HashMap;

/// `requested` workers, lowered so that even when every worker works on the same server at once, that server's
/// [`crate::Caps::max_streams`] holds. A copy within one server streams from one connection into another, so it
/// takes two streams per worker; a copy between two places takes one on each. At least one worker always runs.
pub(super) fn worker_count(items: &[RemoteItem], requested: usize) -> usize {
    let limit = peak_streams_per_worker(items)
        .into_iter()
        .filter_map(|(end, per_worker)| Some(end.max_streams()? / per_worker))
        .min();
    limit.map_or(requested, |cap| requested.min(cap)).max(1)
}

/// The most streams one worker can hold on each server, with a sample endpoint to read its limit from.
fn peak_streams_per_worker(items: &[RemoteItem]) -> Vec<(&Endpoint, usize)> {
    let mut peak: HashMap<&ServerId, (&Endpoint, usize)> = HashMap::new();
    for item in items {
        let per_worker = if item.src.on_same_server(&item.dst) {
            2
        } else {
            1
        };
        for end in [&item.src, &item.dst] {
            let Some(server) = end.server() else { continue };
            let entry = peak.entry(server).or_insert((end, per_worker));
            entry.1 = entry.1.max(per_worker);
        }
    }
    peak.into_values().collect()
}
