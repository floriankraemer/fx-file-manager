//! The Sharing tab of one window: asking the system, editing the draft and what Apply has to write.

use super::apply::ShareJob;
use super::model::{Field, Switch};
use super::sharedraft::{ACCESS, Draft, change, draft, problem, selected};
use super::sharing::{self, Sharing, grant_offered};
use super::subject::Subject;
use super::{Message, Properties, native};
use crate::ops::plain;
use fx_core::meta::share::samba::{self, Access, Samba, Status};
use fx_core::meta::{ModeChange, symbolic};
use std::sync::Arc;
use std::thread;

impl Properties {
    pub(crate) fn with_commands(mut self, commands: Arc<dyn fx_core::meta::share::Runner>) -> Self {
        self.commands = commands;
        self
    }

    /// The folder the Sharing tab is about.
    fn folder(&self) -> Option<&Subject> {
        match self.subjects.as_deref()? {
            [only] if only.is_dir() => Some(only),
            _ => None,
        }
    }

    pub(super) fn awaiting_sharing(&self) -> bool {
        self.sharing.is_none() && self.folder().is_some()
    }

    /// Asks the system in the background; it may take seconds.
    pub(super) fn read_sharing(&self) {
        let Some(subject) = self.folder().cloned() else {
            return;
        };
        let identity = self.identity.clone();
        let commands = Arc::clone(&self.commands);
        let (tx, wake, generation) = (self.tx.clone(), Arc::clone(&self.wake), self.generation);
        thread::spawn(move || {
            let found = sharing::read(commands.as_ref(), &subject, &identity);
            // A closed window has dropped the receiver and wants no answer.
            let _ = tx.send((generation, Message::Shared(Box::new(found))));
            wake();
        });
    }

    fn samba(&self) -> Option<(&Subject, &Samba)> {
        let subject = self.folder()?;
        match &self.sharing {
            Some(Sharing::Samba(samba, _)) if samba.status == Status::Ready => {
                Some((subject, samba))
            }
            _ => None,
        }
    }

    fn share_draft(&self) -> Option<Draft> {
        let (subject, samba) = self.samba()?;
        Some(draft(&subject.path, samba, &self.pending.share))
    }

    /// Runs `change` on the draft while editing is possible, and redraws the tabs.
    fn edit_share(&mut self, change: impl FnOnce(&mut Draft, &mut Option<String>)) {
        let Some(mut draft) = self.share_draft().filter(|_| self.idle()) else {
            return;
        };
        change(&mut draft, &mut self.pending.share.selected);
        self.pending.share.draft = Some(draft);
        self.rebuild(self.totals());
    }

    pub fn switch(&mut self, which: Switch, on: bool) {
        match which {
            Switch::Share => self.edit_share(|draft, _| draft.shared = on),
            Switch::Guest => self.edit_share(|draft, _| draft.settings.guest = on),
            Switch::Grant => {
                if self.idle() {
                    self.pending.share.grant = on;
                    self.rebuild(self.totals());
                }
            }
        }
    }

    pub fn type_share(&mut self, which: Field, text: &str) {
        self.edit_share(|draft, _| match which {
            Field::ShareName => text.clone_into(&mut draft.settings.name),
            Field::Comment => text.clone_into(&mut draft.settings.comment),
        });
    }

    pub fn select_member(&mut self, name: &str) {
        self.pending.share.selected = Some(name.to_owned());
        self.rebuild(self.totals());
    }

    /// The level of the chosen account, by its place in the list of levels.
    pub fn set_member_access(&mut self, choice: u32) {
        let Some((access, _)) = usize::try_from(choice).ok().and_then(|i| ACCESS.get(i)) else {
            return;
        };
        let Some(name) = self.chosen_member() else {
            return;
        };
        self.edit_share(|draft, _| {
            let members = draft.settings.access.iter_mut();
            members
                .filter(|(user, _)| *user == name)
                .for_each(|member| member.1 = *access);
        });
    }

    fn chosen_member(&self) -> Option<String> {
        let draft = self.share_draft()?;
        selected(&draft, &self.pending.share).map(|(name, _)| name.clone())
    }

    pub(super) fn remove_member(&mut self) {
        let Some(name) = self.chosen_member() else {
            return;
        };
        self.edit_share(|draft, _| draft.settings.access.retain(|(user, _)| *user != name));
    }

    /// The text of the field that names an account to share with.
    pub fn member_draft(&mut self) -> &mut String {
        &mut self.member_draft
    }

    pub fn member_error(&self) -> Option<&str> {
        self.member_error.as_deref()
    }

    /// Adds the typed account to read the share, or selects it when it is already there.
    pub fn add_member(&mut self) {
        let name = self.member_draft.trim().to_owned();
        if name.is_empty() || !self.idle() || self.samba().is_none() {
            return;
        }
        self.member_error = None;
        if !samba::valid_user(&name) {
            let message = crate::tr("props.share.bad_user", &[("name", &name)]);
            self.member_error = Some(message);
            return;
        }
        self.member_draft.clear();
        self.edit_share(|draft, selected| {
            let known = draft.settings.access.iter();
            let found = known
                .map(|(user, _)| user.clone())
                .find(|user| user.eq_ignore_ascii_case(&name));
            if found.is_none() {
                draft.settings.access.push((name.clone(), Access::Read));
            }
            *selected = Some(found.unwrap_or(name));
        });
    }

    pub(super) fn share_is_invalid(&self) -> bool {
        self.samba().is_some_and(|(subject, samba)| {
            problem(&subject.path, samba, &self.pending.share).is_some()
        })
    }

    /// What Apply has to tell Samba.
    pub(super) fn share_job(&self) -> Option<ShareJob> {
        let (subject, samba) = self.samba()?;
        let (current, wanted) = change(&subject.path, samba, &self.pending.share)?;
        Some(ShareJob {
            commands: Arc::clone(&self.commands),
            path: subject.path.clone(),
            current,
            wanted,
        })
    }

    fn grant(&self) -> Option<(&Subject, u32, ModeChange)> {
        let (subject, samba) = self.samba().filter(|_| self.pending.share.grant)?;
        let draft = draft(&subject.path, samba, &self.pending.share);
        let (mode, change) = grant_offered(subject, &self.identity, &draft, self.pending.mode)?;
        Some((subject, mode, change))
    }

    /// The permissions to add along with the share.
    pub(super) fn grant_change(&self) -> Option<(std::path::PathBuf, ModeChange)> {
        let (subject, _, change) = self.grant()?;
        Some((subject.path.clone(), change))
    }

    pub(super) fn grant_question(&self) -> Option<String> {
        let (subject, mode, change) = self.grant()?;
        let kind = fx_core::EntryKind::Dir;
        let args = [
            ("name", subject.name()),
            ("from", symbolic(kind, mode)),
            ("to", symbolic(kind, change.apply(mode))),
        ];
        let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
        Some(crate::tr("props.share.confirm_grant", &args))
    }

    /// Opens a dialog of the system, which may take a while to come up.
    pub(super) fn open_system(&self, program: &'static str, args: &'static [&'static str]) {
        let commands = Arc::clone(&self.commands);
        let (tx, wake, generation) = (self.tx.clone(), Arc::clone(&self.wake), self.generation);
        thread::spawn(move || {
            let error = match commands.run(program, args) {
                Ok(output) if output.ok => return,
                Ok(output) => output.stderr.trim().to_owned(),
                Err(error) => plain(&error),
            };
            let message = crate::tr("props.share.open_failed", &[("error", &error)]);
            // A closed window has dropped the receiver and wants no answer.
            let _ = tx.send((generation, Message::Failed(message)));
            wake();
        });
    }

    pub(super) fn show_sharing_dialog(&mut self) {
        let title = crate::t("props.tab.sharing");
        if let Err(error) = native::show_page(&self.paths[0], title) {
            let args = [("error", &*plain(&error))];
            self.error = Some(crate::tr("props.share.open_failed", &args));
        }
    }
}
