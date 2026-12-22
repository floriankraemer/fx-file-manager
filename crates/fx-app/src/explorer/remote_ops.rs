//! File operations on servers: the connection checks, delete, rename, new folder, copy and move.

use super::Explorer;
use crate::jobs::Work;
use crate::ops::{Job, NoticeKind, display_name, plain};
use crate::remote_ops;
use crate::remote_paths::{child_of, is_remote_path, location_of, path_of, remote_of};
use crate::undo::Direction;
use fx_core::{Endpoint, FileSystem, Location, Op, RemoteRequest, ServerId};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl Explorer {
    /// True for paths on a server whose deletes cannot be undone, so the UI must ask first.
    pub fn must_delete_permanently(&self, paths: &[PathBuf]) -> bool {
        let on_server = paths.first().is_some_and(|path| is_remote_path(path));
        on_server
            && self
                .remote_delete_prompt(paths)
                .is_none_or(|prompt| prompt.permanent)
    }

    /// The live connection of `server`, or a notice that there is none.
    fn live_fs(&mut self, server: &ServerId) -> Option<Arc<dyn FileSystem>> {
        let fs = self.remotes.connections.live(server);
        if fs.is_none() {
            self.notify(NoticeKind::Error, crate::t("error.not_connected"));
        }
        fs
    }

    /// Like [`Explorer::live_fs`], for a server that must accept changes.
    fn writable_fs(&mut self, server: &ServerId) -> Option<Arc<dyn FileSystem>> {
        let fs = self.live_fs(server)?;
        if !fs.caps().writable {
            self.notify(NoticeKind::Error, crate::t("notice.server_read_only"));
            return None;
        }
        Some(fs)
    }

    /// The connection an undo or redo of the next entry runs on. Without a live, writable one the entry stays
    /// in the history, so it can be replayed after reconnecting.
    pub(super) fn replay_fs(
        &mut self,
        server: &ServerId,
        direction: Direction,
    ) -> Option<Arc<dyn FileSystem>> {
        let fs = self.remotes.connections.live(server);
        let reason = match &fs {
            None => "error.not_connected",
            Some(fs) if !fs.caps().writable => "notice.server_read_only",
            Some(_) => return fs,
        };
        let (key, label) = match direction {
            Direction::Undo => ("undo.failed", self.history.undo_label()),
            Direction::Redo => ("undo.redo_failed", self.history.redo_label()),
        };
        let text = crate::tr(
            key,
            &[
                ("label", &label.unwrap_or_default()),
                ("error", crate::t(reason)),
            ],
        );
        if self.history.run.is_some() {
            self.history.failure = Some(text.clone());
        }
        self.notify(NoticeKind::Error, text);
        None
    }

    /// Whether changes to `path` are allowed: always on this machine, on a server only while it is live and writable.
    fn accepts_changes(&mut self, path: &Path) -> bool {
        let Some(remote) = remote_of(path) else {
            return true;
        };
        self.writable_fs(&remote.server).is_some()
    }

    pub(super) fn delete_remote(&mut self, paths: Vec<PathBuf>) {
        let Some(remote) = paths.first().and_then(|path| remote_of(path)) else {
            return;
        };
        let Some(fs) = self.writable_fs(&remote.server) else {
            return;
        };
        let permanent = !fs.caps().trash;
        let job = move || remote_ops::delete(fs, paths, permanent);
        self.submit(Job::Remote(Box::new(job)));
    }

    pub(super) fn rename_remote(&mut self, from: PathBuf, new_name: &str) {
        let Some(remote) = remote_of(&from) else {
            return;
        };
        let Some(fs) = self.writable_fs(&remote.server) else {
            return;
        };
        if !fs.caps().rename {
            return self.notify(NoticeKind::Error, crate::t("notice.server_unsupported"));
        }
        let parent = remote.parent().map(Location::Remote);
        let Some(to) = parent.and_then(|folder| child_of(&folder, OsStr::new(new_name))) else {
            return self.notify(NoticeKind::Error, crate::t("notice.rename_impossible"));
        };
        let to = path_of(&to);
        let job = move || remote_ops::rename(fs, from, to);
        self.submit(Job::Remote(Box::new(job)));
    }

    pub(super) fn create_folder_remote(&mut self, name: &str) {
        let folder = self.active().location().clone();
        let Location::Remote(remote) = &folder else {
            return;
        };
        let Some(fs) = self.writable_fs(&remote.server) else {
            return;
        };
        let Some(at) = child_of(&folder, OsStr::new(name)) else {
            return self.notify(NoticeKind::Error, crate::t("notice.rename_impossible"));
        };
        let path = path_of(&at);
        let job = move || remote_ops::create_folder(fs, path);
        self.submit(Job::Remote(Box::new(job)));
    }

    /// Whether a drag from `sources` to `dest` stays on one server, the only case where it moves by default.
    pub(super) fn crosses_servers(sources: &[PathBuf], dest: &Path) -> bool {
        let server = |path: &Path| remote_of(path).map(|remote| remote.server);
        let dest_server = server(dest);
        let any_remote = dest_server.is_some() || sources.iter().any(|s| is_remote_path(s));
        any_remote && sources.iter().any(|source| server(source) != dest_server)
    }

    /// Copies or moves with a server on at least one side, as a background transfer.
    pub(super) fn transfer_remote(&mut self, sources: Vec<PathBuf>, dest: &Path, copy: bool) {
        let mut changed = vec![dest];
        if !copy {
            changed.extend(sources.iter().map(PathBuf::as_path));
        }
        if !changed.into_iter().all(|path| self.accepts_changes(path)) {
            return;
        }
        let Some(request) = self.remote_request(&sources, dest, copy) else {
            return;
        };
        let label = self.remote_label(&sources, dest, copy);
        self.transfers.submit(Work::Remote(request), label);
    }

    fn remote_request(
        &mut self,
        sources: &[PathBuf],
        dest: &Path,
        copy: bool,
    ) -> Option<RemoteRequest> {
        let dest_end = self.endpoint(dest)?;
        let ends = sources
            .iter()
            .map(|source| self.endpoint(source))
            .collect::<Option<Vec<_>>>()?;
        let op = if copy { Op::Copy } else { Op::Move };
        let workers = self.settings.servers.parallel_transfers;
        let policy = self.settings.conflict_policy.into();
        RemoteRequest::into_dir(ends, &dest_end, op, policy, workers)
            .map_err(|e| self.notify(NoticeKind::Error, plain(&e)))
            .ok()
    }

    fn endpoint(&mut self, path: &Path) -> Option<Endpoint> {
        match location_of(path) {
            Location::Local(local) => Endpoint::local(&local)
                .map_err(|e| self.notify(NoticeKind::Error, plain(&e)))
                .ok(),
            Location::Remote(remote) => {
                let fs = self.live_fs(&remote.server)?;
                Some(Endpoint::remote(remote, fs))
            }
        }
    }

    /// "Copying 3 items to Documents", naming the server on whichever side is one.
    pub(super) fn remote_label(&self, sources: &[PathBuf], dest: &Path, copy: bool) -> String {
        let key = if copy {
            "transfer.copying"
        } else {
            "transfer.moving"
        };
        let dest_name = match remote_of(dest) {
            Some(_) => self.server_folder_name(dest),
            None => self.dest_with_origin(sources, dest),
        };
        crate::tn(key, sources.len() as u64, &[("dest", &dest_name)])
    }

    fn dest_with_origin(&self, sources: &[PathBuf], dest: &Path) -> String {
        let name = display_name(dest);
        let origin = sources.iter().find_map(|source| remote_of(source));
        let Some(origin) = origin else {
            return name;
        };
        let server = self.server_name(&origin.server);
        crate::tr(
            "transfer.dest_from_server",
            &[("dest", &name), ("server", &server)],
        )
    }

    /// "Server · folder" for a path on a server.
    pub(super) fn server_folder_name(&self, path: &Path) -> String {
        let Some(remote) = remote_of(path) else {
            return display_name(path);
        };
        format!(
            "{} · {}",
            self.server_name(&remote.server),
            display_name(path)
        )
    }

    fn server_name(&self, id: &ServerId) -> String {
        self.server(id)
            .map_or_else(|| id.to_string(), |profile| profile.name.clone())
    }
}
