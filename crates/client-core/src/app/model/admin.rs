//! Administration menu (F13, F26, F40–F41, F57, F73, F119, F236), for whoever one
//! of its tabs is open to (F601): it translates the forms into requests, those
//! of each tab in its own module.
//! The server remains the only judge: its refusals are displayed in the menu.

use disvoice_protocol::{ClientMessage, ErrorCode};

use super::super::command::{Command, Purpose};
use super::super::field_text::Revisions;
use super::super::intent::{AdminIntent, AdminServerIntent};
use super::super::panels::Panel;
use super::super::panels::admin::AdminPanel;
use super::super::states::ServerStates;
use super::AppModel;
use crate::i18n::{AdminAction, AdminLabel, AdminText, MembersLabel, Notice, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use agreement::Change;

pub(crate) mod agreement;
mod channels;
mod member_lists;
mod members;
pub(crate) mod moves;
pub(crate) mod page;
mod role_holders;
pub(crate) mod roles;
mod scope_settings;
pub(crate) mod see_as;
mod server;

/// Administration request and its name, to explain a refusal.
pub(super) type Request = (ClientMessage, AdminAction);

impl AppModel {
    pub(super) fn admin(&mut self, action: AdminIntent, states: &dyn ServerStates) -> Vec<Command> {
        if action == AdminIntent::Open {
            self.open_admin(states);
            return Vec::new();
        }
        if let AdminIntent::ShowTab(tab) = action {
            return self.show_admin_tab(tab, states);
        }
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        if action == AdminIntent::Close {
            self.close_panel();
            return Vec::new();
        }
        let Some(state) = states.state(panel.server) else {
            panel.error = Some(Translated::new(|lang| {
                AdminLabel::NotConnected.text(lang).to_owned()
            }));
            return Vec::new();
        };
        // Pressed just before its tab was lost (F601).
        if !page::opens(panel.tab, state) {
            return Vec::new();
        }
        panel.error = None;
        let server = panel.server;
        if let AdminIntent::Server(AdminServerIntent::SetVideoLimit(limit)) = action {
            return self.change_limit(server, state, limit);
        }
        let form = Form {
            panel,
            revisions: &mut self.revisions,
        };
        let command = apply(form, action, state);
        if let Some(command) = &command {
            self.change_leaves(command);
        }
        command.into_iter().collect()
    }

    /// Opens the page of the displayed server on the first tab open to me, if
    /// there is one (F40, F601).
    fn open_admin(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.selected() else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        if let Some(tab) = page::tabs(state).next() {
            let panel = AdminPanel::new(server, tab, &mut self.revisions);
            self.panel = Some(Panel::Admin(Box::new(panel)));
        }
    }

    /// Refusal of `server` (`forbidden`, `invalid_state`, `not_found`...):
    /// said in its menu if it is open, otherwise in the banner.
    pub(super) fn admin_failed(
        &mut self,
        server: ServerId,
        action: AdminAction,
        error: &RequestError,
    ) {
        // Asked again once connected (F579).
        if action == AdminAction::PlaybackStatus && *error == RequestError::Interrupted {
            return;
        }
        // Refused, the row stays where it is: the arrows start again from there.
        if matches!(action, AdminAction::MoveChannel | AdminAction::MoveCategory)
            && let Some(Panel::Admin(panel)) = self.panel.as_mut()
            && panel.server == server
        {
            panel.channels.moving = None;
        }
        if action == AdminAction::MoveRole
            && let Some(Panel::Admin(panel)) = self.panel.as_mut()
            && panel.server == server
        {
            panel.roles.moving = None;
        }
        // Another admin deleted it first (F569).
        let deletes = matches!(
            action,
            AdminAction::DeleteChannel | AdminAction::DeleteCategory | AdminAction::DeleteRole
        );
        if deletes && *error == RequestError::Rejected(ErrorCode::NotFound) {
            return;
        }
        if self.member_action_failed(server, action, error) {
            return;
        }
        let reason = match members::keeps_last_admin(action, error) {
            true => Translated::new(|lang| MembersLabel::LastAdmin.text(lang).to_owned()),
            false => roles::refusal(action, error, self.zone),
        };
        self.say_refusal(server, action, &reason);
    }

    /// Says why `server` refused: in its menu if it is open, otherwise in the
    /// banner.
    fn say_refusal(&mut self, server: ServerId, action: AdminAction, reason: &Translated) {
        let text = Notice::new(|lang| {
            let reason = reason.text(lang).to_owned();
            AdminText::Failed { action, reason }
        });
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => panel.error = Some(text.text),
            Some(_) | None => self.tell(text),
        }
    }
}

/// The open menu and what is needed to rewrite its fields.
struct Form<'a> {
    panel: &'a mut AdminPanel,
    revisions: &'a mut Revisions,
}

impl Form<'_> {
    /// Input refused: the rule to follow, displayed in the menu.
    fn refuse(&mut self, rule: AdminLabel) {
        self.panel.error = Some(Translated::new(|lang| rule.text(lang).to_owned()));
    }
}

/// The request of the menu, as the runtime sends it: a change that the server
/// may ask to agree to goes with itself, to be sent again.
pub(super) fn command(server: ServerId, (message, action): Request) -> Command {
    match Change::of(&message, action) {
        Some(change) => changing(server, change),
        None => Command::Request {
            server,
            message,
            purpose: Purpose::Admin(action),
        },
    }
}

fn changing(server: ServerId, change: Change) -> Command {
    Command::Request {
        server,
        message: change.request.clone(),
        purpose: Purpose::Change(Box::new(change)),
    }
}

fn apply(form: Form<'_>, action: AdminIntent, state: &ServerState) -> Option<Command> {
    let server = form.panel.server;
    let request = match action {
        // Handled above, without a request.
        AdminIntent::Open | AdminIntent::Close | AdminIntent::ShowTab(_) => None,
        AdminIntent::Fold(list) => {
            form.panel.fold(list);
            None
        }
        AdminIntent::Agree(impact) => {
            return agreement::agree(form.panel, impact, state)
                .map(|change| changing(server, change));
        }
        AdminIntent::SeeAs(action) => {
            see_as::act(form.panel, action, state);
            None
        }
        AdminIntent::Channels(action) => return channels::act(form, action, state),
        AdminIntent::Roles(action) => roles::act(form, action, state),
        AdminIntent::Members(action) => members::act(form, action, state),
        AdminIntent::Server(action) => server::act(form, action),
    };
    request.map(|request| command(server, request))
}
