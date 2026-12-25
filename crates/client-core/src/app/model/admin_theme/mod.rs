//! The theme an admin gives to their server (F506), in the "Theme" tab of the
//! admin menu: the file chosen is prepared as in the "Appearance" tab and
//! shown before anything is sent, then [`sending`] gives it, or removes the
//! one in place. What each server has in progress goes on when the menu
//! closes, and what it has to say waits in its tab: nothing is ever said about
//! a server at another one.

mod sending;
mod step;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::{Role, ThemeId};

use super::super::command::Command;
use super::super::intent::{AdminTab, SendId, ServerThemeIntent};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::super::themes::import::{ImportRefusal, PreparedTheme};
use super::AppModel;
use crate::servers::ServerId;
pub(crate) use step::{Failure, Offer, Since, Step, Upload};

/// The theme this client gave: shown until the server gives it back, and if
/// this client ignores the themes of the servers.
#[derive(Debug, Clone)]
pub(crate) struct Given {
    pub(crate) theme: Arc<PreparedTheme>,
    since: Since,
}

impl Given {
    /// Is it the theme `id`, as far as one knows?
    pub(crate) fn is(&self, id: ThemeId) -> bool {
        self.since == Since::One(Some(id))
    }
}

/// What is in progress at a server, and what it left.
#[derive(Debug, Clone, Default)]
pub(crate) struct Work {
    pub(crate) step: Step,
    pub(crate) given: Option<Given>,
    /// What `step` says has been on screen: it goes with the menu.
    seen: bool,
}

/// What each server has in progress.
#[derive(Debug, Clone, Default)]
pub(crate) struct AdminThemes {
    works: HashMap<ServerId, Work>,
    /// Uploads no longer wanted, to be cancelled.
    abandoned: Vec<(ServerId, Upload)>,
}

impl AdminThemes {
    pub(crate) fn get(&self, server: ServerId) -> Option<&Work> {
        self.works.get(&server)
    }

    /// The server whose theme is being prepared under `ticket`.
    pub(crate) fn awaiting(&self, ticket: u64) -> Option<ServerId> {
        let mut works = self.works.iter();
        works.find_map(|(server, work)| {
            matches!(work.step, Step::Preparing(awaited) if awaited == ticket).then_some(*server)
        })
    }

    /// The server leaves the list.
    pub(super) fn forget(&mut self, server: ServerId) -> Vec<Command> {
        self.stop(server);
        self.cancelled()
    }

    /// Nothing is in progress at `server` any more.
    fn stop(&mut self, server: ServerId) {
        if let Some(offer) = self.works.remove(&server).and_then(|w| w.step.into_offer()) {
            self.abandon(server, offer);
        }
    }

    /// `offer` is given up: so is what the server keeps of it.
    fn abandon(&mut self, server: ServerId, offer: Offer) {
        let upload = offer.upload.map(|upload| (server, upload));
        self.abandoned.extend(upload);
    }

    /// What `server` has in progress becomes `step`, to be seen.
    fn put(&mut self, server: ServerId, step: Step) {
        let work = self.works.entry(server).or_default();
        work.seen = false;
        work.step = step;
    }

    /// Takes what `server` has in progress; [`Self::put`] says what follows.
    fn take(&mut self, server: ServerId) -> Step {
        let work = self.works.get_mut(&server);
        work.map(|work| std::mem::take(&mut work.step))
            .unwrap_or_default()
    }

    fn dismiss(&mut self, server: ServerId) {
        let step = self.take(server);
        match step {
            Step::Offered(offer) => self.abandon(server, offer),
            step => self.put(server, step.dismissed()),
        }
    }

    fn cancelled(&mut self) -> Vec<Command> {
        let abandoned = self.abandoned.drain(..);
        abandoned
            .map(|(server, upload)| Command::CancelUploads {
                server,
                send: upload.send,
                uploads: upload.id.into_iter().collect(),
            })
            .collect()
    }
}

impl AppModel {
    pub(super) fn admin_theme_intent(
        &mut self,
        action: ServerThemeIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let ServerThemeIntent::Choose(server, path) = action {
            return self.choose_server_theme(server, path, states);
        }
        let Some(server) = self.theme_tab().filter(|server| admin_of(states, *server)) else {
            return Vec::new();
        };
        match action {
            ServerThemeIntent::Choose(..) => {}
            ServerThemeIntent::Send => return self.give_theme(server, states),
            ServerThemeIntent::Remove => {
                let step = match (announced(states, server), self.admin_themes.take(server)) {
                    (Some(theme), step) if !step.busy() => {
                        Step::AskRemoval(theme, step.into_offer())
                    }
                    (_, step) => step,
                };
                self.admin_themes.put(server, step);
            }
            ServerThemeIntent::ConfirmRemove => return self.remove_server_theme(server),
            ServerThemeIntent::Dismiss => self.admin_themes.dismiss(server),
        }
        Vec::new()
    }

    /// A file chosen in the system picker: another one shown, or being read,
    /// is given up. What the server is being asked goes first.
    fn choose_server_theme(
        &mut self,
        server: ServerId,
        path: PathBuf,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let waits = self
            .admin_themes
            .get(server)
            .is_some_and(|work| work.step.busy() && !matches!(work.step, Step::Preparing(_)));
        if waits || !admin_of(states, server) || self.slot(server).is_none() {
            return Vec::new();
        }
        if let Some(offer) = self.admin_themes.take(server).into_offer() {
            self.admin_themes.abandon(server, offer);
        }
        let ticket = self.revisions.next();
        self.admin_themes.put(server, Step::Preparing(ticket));
        vec![Command::PrepareTheme { ticket, path }]
    }

    /// The theme `server` waited for is prepared, or refused.
    pub(super) fn server_theme_prepared(
        &mut self,
        server: ServerId,
        outcome: Result<PreparedTheme, ImportRefusal>,
    ) {
        let step = match outcome {
            Err(refusal) => Step::Refused(refusal),
            Ok(theme) => match theme.values() {
                None => Step::Refused(ImportRefusal::NotPrepared),
                Some(values) => Step::Offered(Offer {
                    theme: Arc::new(theme),
                    values,
                    upload: None,
                    failure: None,
                }),
            },
        };
        self.admin_themes.put(server, step);
    }

    /// Escape in the "Theme" tab: gives up what it asks. `false` if it asks
    /// nothing.
    pub(super) fn cancel_server_theme(&mut self) -> bool {
        let asking = self.theme_tab().filter(|server| {
            let work = self.admin_themes.get(*server);
            work.is_some_and(|work| {
                matches!(
                    work.step,
                    Step::Offered(_) | Step::AskRemoval(..) | Step::NotRemoved(_, Some(_))
                )
            })
        });
        if let Some(server) = asking {
            self.admin_themes.dismiss(server);
        }
        asking.is_some()
    }

    /// Is a theme on screen that the server has not been given yet?
    pub(super) fn offers_server_theme(&self) -> bool {
        let work = self.theme_tab().map(|server| self.admin_themes.get(server));
        work.flatten()
            .is_some_and(|work| !work.step.busy() && work.step.offer().is_some())
    }

    /// The server whose "Theme" tab is on screen.
    fn theme_tab(&self) -> Option<ServerId> {
        match &self.panel {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Theme => Some(panel.server),
            _ => None,
        }
    }

    /// What is in progress follows the servers and the screen: a server I am
    /// no longer an admin of has nothing left, what has been seen goes with
    /// the menu.
    pub(super) fn settle_admin_themes(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let shown = self.theme_tab();
        let menu = match &self.panel {
            Some(Panel::Admin(panel)) => Some(panel.server),
            _ => None,
        };
        let servers: Vec<ServerId> = self.admin_themes.works.keys().copied().collect();
        for server in servers {
            let online = self.slot(server).is_some_and(super::Slot::is_online);
            if online && !admin_of(states, server) {
                self.admin_themes.stop(server);
                continue;
            }
            if let Some(work) = self.admin_themes.works.get_mut(&server) {
                work.seen |= shown == Some(server);
                if online {
                    work.follow(announced(states, server));
                } else {
                    work.step.disconnected();
                }
                if menu != Some(server) && work.seen && !work.step.busy() {
                    self.admin_themes.stop(server);
                }
            }
        }
        self.admin_themes.cancelled()
    }
}

impl Work {
    /// The server announces this theme.
    fn follow(&mut self, announced: Option<ThemeId>) {
        if let Step::Setting(_, _, since) = &mut self.step {
            since.follow(announced);
        }
        if let Some(given) = &mut self.given {
            given.since.follow(announced);
            if matches!(given.since, Since::One(None) | Since::More) {
                self.given = None;
                if matches!(self.step, Step::Given) {
                    self.step = Step::Idle;
                }
            }
        }
        // The question named another theme.
        if matches!(self.step, Step::AskRemoval(asked, _) if announced != Some(asked)) {
            self.step = std::mem::take(&mut self.step).dismissed();
        }
    }
}

/// Am I an admin of `server`, as it last said?
fn admin_of(states: &dyn ServerStates, server: ServerId) -> bool {
    let state = states.state(server);
    state.is_some_and(|state| state.role() == Role::Admin)
}

fn announced(states: &dyn ServerStates, server: ServerId) -> Option<ThemeId> {
    states.state(server)?.server_theme()
}
