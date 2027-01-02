//! Settings of the server, of a category or of a channel (F611 to F614): what
//! each gesture sends, and when they are read again while they are shown. The
//! rules of the requests are those of [`ScopePanel`]; what a place follows is
//! worked out by the server alone.

use std::time::Duration;

use disvoice_protocol::{
    ChannelAction, ClientMessage, RightState, RoleId, RoleIds, ServerMessage, SettingKey,
    SettingValue, SettingsEvent, SettingsRequest, SettingsScope,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::ScopePanel;
use super::super::AppModel;
use super::Request;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// May these settings be open? They are for the admins (F601), and go with the
/// category or the channel.
pub(super) fn shown(scope: SettingsScope, state: &ServerState) -> bool {
    let there = match scope {
        SettingsScope::Server => true,
        SettingsScope::Category { category_id } => {
            let mut categories = state.categories().iter();
            categories.any(|category| category.id == category_id)
        }
        SettingsScope::Channel { channel_id } => state.channel(channel_id).is_some(),
    };
    there && state.may(ServerRight::Administer)
}

/// The name of a change of this setting, for a refusal.
fn name(key: SettingKey) -> AdminAction {
    match key {
        SettingKey::Allowed { action } => AdminAction::Allowed(action),
        SettingKey::History => AdminAction::History,
        SettingKey::Formatting => AdminAction::Formatting,
        SettingKey::KeepFiles | SettingKey::KeepMessages => AdminAction::Retention,
        SettingKey::Bitrate => AdminAction::Bitrate,
    }
}

/// A value of its own.
pub(super) fn set(scope: SettingsScope, value: SettingValue) -> Request {
    let action = name(value.key());
    let request = SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    };
    (ClientMessage::Settings(request), action)
}

/// What is above, for this setting.
pub(super) fn reset(scope: SettingsScope, key: SettingKey) -> Request {
    let request = SettingsRequest::ResetSetting {
        scope,
        key,
        confirmed: None,
    };
    (ClientMessage::Settings(request), name(key))
}

/// What is above, for everything.
pub(super) fn reset_all(scope: SettingsScope) -> Request {
    let request = SettingsRequest::ResetSettings {
        scope,
        confirmed: None,
    };
    (ClientMessage::Settings(request), AdminAction::ResetSettings)
}

/// The whole list of an action once this role is ticked or not. Ticked, it
/// takes the place of those that have its rights too. `None`: the list was
/// not read yet, the role is gone, or it just got this from one ticked before.
pub(super) fn with_role(
    open: &ScopePanel,
    state: &ServerState,
    (action, role, ticked): (ChannelAction, RoleId, RightState),
) -> Option<RoleIds> {
    let roles = state.roles();
    roles.get(role)?;
    let others = open.roles(action)?.iter().copied();
    // One deleted since would have the whole list refused; one this version
    // cannot show keeps what it has (F624).
    let others = others.filter(|id| *id != role && roles.exists(*id));
    let others: Vec<RoleId> = others.collect();
    let list = match ticked {
        RightState::Given if roles.listed_above(role, &others).is_some() => return None,
        RightState::Given => {
            let apart = others.into_iter();
            let apart = apart.filter(|id| roles.listed_above(*id, &[role]).is_none());
            apart.chain([role]).collect()
        }
        RightState::NotGiven => others,
    };
    RoleIds::new(list).ok()
}

impl AppModel {
    /// After an action, an event, an answer or a wait: what the settings shown
    /// have to ask for.
    pub(super) fn settle_scope_settings(&mut self) -> Vec<Command> {
        if self.admin_page_waits() {
            return Vec::new();
        }
        let now = self.storage.clock.now();
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        let server = panel.server;
        let revisions = &mut self.revisions;
        let open = panel.channels.settings.as_mut();
        let asked = open.and_then(|open| open.next(now, || revisions.next()));
        let asked = asked.map(|(ticket, request)| Command::Request {
            server,
            message: ClientMessage::Settings(request),
            purpose: Purpose::ScopeSettings(ticket),
        });
        asked.into_iter().collect()
    }

    /// The settings could not be read, for this reason. Read, they come as an
    /// event.
    pub(in super::super) fn scope_settings_refused(
        &mut self,
        server: ServerId,
        ticket: u64,
        error: RequestError,
    ) -> Vec<Command> {
        let now = self.storage.clock.now();
        if let Some(open) = self.scope_settings_of(server) {
            open.refused(ticket, error, now);
        }
        self.settle_scope_settings()
    }

    /// Time left before they are read again.
    pub(super) fn scope_settings_due_in(&self) -> Option<Duration> {
        let Some(Panel::Admin(panel)) = &self.panel else {
            return None;
        };
        let open = panel.channels.settings.as_ref()?;
        open.due_in(self.storage.clock.now())
    }

    /// The settings read, and what may change them: a setting, the place of a
    /// channel, the roles.
    pub(in super::super) fn scope_settings_event(&mut self, event: &ServerEvent) {
        let now = self.storage.clock.now();
        let Some(open) = self.scope_settings_of(event.server) else {
            return;
        };
        let message = match &event.kind {
            ServerEventKind::Synchronized => return open.connected(),
            ServerEventKind::Message(message) => message,
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => return,
        };
        if let ServerMessage::Settings(SettingsEvent::Settings { scope, settings }) = &**message {
            open.told(*scope, settings, now);
        }
        let moved = matches!(
            &**message,
            ServerMessage::Settings(SettingsEvent::SettingsChanged)
                | ServerMessage::Roles(_)
                | ServerMessage::LayoutChanged { .. }
                | ServerMessage::ViewRefreshed { .. }
        );
        if moved {
            open.moved();
        }
    }

    /// A change of the page leaves, agreed to or not yet.
    pub(super) fn change_leaves(&mut self, command: &Command) {
        if let Command::Request {
            server,
            message: ClientMessage::Settings(request),
            purpose: Purpose::Change(_),
        } = command
            && let Some(open) = self.scope_settings_of(*server)
        {
            open.leaves(request);
        }
    }

    /// The server applied a change: the settings shown are read again.
    pub(in super::super) fn change_applied(
        &mut self,
        server: ServerId,
        request: &ClientMessage,
    ) -> Vec<Command> {
        if !matches!(request, ClientMessage::Settings(_)) {
            return Vec::new();
        }
        if let Some(open) = self.scope_settings_of(server) {
            open.applied();
        }
        self.settle_scope_settings()
    }

    /// It refused one, or asks for an agreement first.
    pub(super) fn change_not_applied(&mut self, server: ServerId, request: &ClientMessage) {
        if let ClientMessage::Settings(request) = request
            && let Some(open) = self.scope_settings_of(server)
        {
            open.not_applied(request);
        }
    }

    fn scope_settings_of(&mut self, server: ServerId) -> Option<&mut ScopePanel> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => panel.channels.settings.as_mut(),
            Some(_) | None => None,
        }
    }
}
