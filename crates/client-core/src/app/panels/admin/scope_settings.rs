//! The settings of the server, of a category or of a channel, open on the right
//! of the "Channels" tab (F611, F612): what the server last said of them, read
//! again when they may have changed. Nothing is worked out here.
//!
//! A list of roles is sent whole. Until what was sent is read back, the next
//! box ticked starts from it: starting from what is shown would undo the
//! previous one. The server takes the requests of a connection in their order:
//! a reading sent after a change has it, whenever its `ack` comes.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelAction, RoleId, RoleIds, ScopeSettings, SettingKey, SettingState, SettingValue,
    SettingsRequest, SettingsScope,
};

use super::asking::{Asking, Refusal};
use crate::servers::RequestError;

/// The settings of a place, open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopePanel {
    scope: SettingsScope,
    /// The last answer.
    read: Option<Box<ScopeSettings>>,
    /// Why there is none yet.
    failed: Option<RequestError>,
    asking: Asking,
    /// In the order they left.
    sent: Vec<SentList>,
}

/// A list sent, and not read back yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SentList {
    action: ChannelAction,
    roles: RoleIds,
    /// A reading left after it: its answer replaces it.
    read: bool,
}

impl ScopePanel {
    /// The settings of this place, to be read.
    pub(crate) fn new(scope: SettingsScope) -> Self {
        Self {
            scope,
            read: None,
            failed: None,
            asking: Asking::new(),
            sent: Vec::new(),
        }
    }

    pub(crate) fn scope(&self) -> SettingsScope {
        self.scope
    }

    /// What the server last said of them.
    pub(crate) fn settings(&self) -> Option<&ScopeSettings> {
        self.read.as_deref()
    }

    /// Why they could not be read.
    pub(crate) fn failure(&self) -> Option<&RequestError> {
        self.failed.as_ref()
    }

    /// The roles that a change of this list starts from; `None` before the
    /// first reading, or if the action does not exist there.
    pub(crate) fn roles(&self, action: ChannelAction) -> Option<&[RoleId]> {
        let mut sent = self.sent.iter().rev();
        let sent = sent.find(|list| list.action == action);
        let roles = match sent {
            Some(list) => &list.roles,
            None => self.list(action)?.value(),
        };
        Some(roles.as_slice())
    }

    fn list(&self, action: ChannelAction) -> Option<&SettingState<RoleIds>> {
        let mut lists = self.settings()?.allowed.as_slice().iter();
        let list = lists.find(|list| list.action == action)?;
        Some(&list.roles.state)
    }

    /// This change leaves for the server.
    pub(crate) fn leaves(&mut self, request: &SettingsRequest) {
        let lists = self.made_by(request).into_iter();
        self.sent.extend(lists.map(|(action, roles)| SentList {
            action,
            roles,
            read: false,
        }));
    }

    /// The lists of this place as this change makes them; given back, they are
    /// those of above.
    fn made_by(&self, request: &SettingsRequest) -> Vec<(ChannelAction, RoleIds)> {
        let above = |action| Some((action, self.above(action)?.clone()));
        match request {
            SettingsRequest::SetSetting {
                scope,
                value: SettingValue::Allowed { action, roles },
                ..
            } if *scope == self.scope => vec![(*action, roles.clone())],
            SettingsRequest::ResetSetting {
                scope,
                key: SettingKey::Allowed { action },
                ..
            } if *scope == self.scope => above(*action).into_iter().collect(),
            SettingsRequest::ResetSettings { scope, .. } if *scope == self.scope => {
                ChannelAction::ALL.into_iter().filter_map(above).collect()
            }
            SettingsRequest::SetSetting { .. }
            | SettingsRequest::ResetSetting { .. }
            | SettingsRequest::ResetSettings { .. }
            | SettingsRequest::FetchSettings { .. }
            | SettingsRequest::ExplainAccess { .. } => Vec::new(),
        }
    }

    /// The list that it follows, or would follow again.
    fn above(&self, action: ChannelAction) -> Option<&RoleIds> {
        match self.list(action)? {
            SettingState::Own { above, .. } => above.as_ref().map(|above| &above.value),
            SettingState::Followed(above) => Some(&above.value),
        }
    }

    /// The server applied a change: what it makes is read at once.
    pub(crate) fn applied(&mut self) {
        self.asking.hurry();
    }

    /// It refused this one, or asks for an agreement first: the lists it made
    /// are forgotten, not those of the other changes.
    pub(crate) fn not_applied(&mut self, request: &SettingsRequest) {
        for (action, roles) in self.made_by(request) {
            let mut sent = self.sent.iter();
            if let Some(at) = sent.position(|list| list.action == action && list.roles == roles) {
                self.sent.remove(at);
            }
        }
        self.asking.moved();
    }

    /// They may have changed.
    pub(crate) fn moved(&mut self) {
        self.asking.moved();
    }

    /// Connected again: nothing that was on its way will be answered.
    pub(crate) fn connected(&mut self) {
        self.asking = Asking::new();
        self.sent.clear();
    }

    /// What to send now, if anything, under this ticket.
    pub(crate) fn next(
        &mut self,
        now: Instant,
        ticket: impl FnOnce() -> u64,
    ) -> Option<(u64, SettingsRequest)> {
        let ticket = self.asking.next(now, ticket)?;
        for list in &mut self.sent {
            list.read = true;
        }
        let request = SettingsRequest::FetchSettings { scope: self.scope };
        Some((ticket, request))
    }

    /// The settings of a place, as the server has them; those of another one
    /// are ignored.
    pub(crate) fn told(&mut self, scope: SettingsScope, settings: &ScopeSettings, now: Instant) {
        if scope == self.scope {
            self.asking.answered(now);
            self.sent.retain(|list| !list.read);
            (self.read, self.failed) = (Some(Box::new(settings.clone())), None);
        }
    }

    /// The reading `ticket` is refused or lost: what was read before stays.
    pub(crate) fn refused(&mut self, ticket: u64, error: RequestError, now: Instant) {
        if self.asking.refused(ticket, &error, now) == Refusal::Said {
            self.failed = Some(error);
        }
    }

    /// Time left before [`ScopePanel::next`] has something to send; `None` if
    /// nothing is to come.
    pub(crate) fn due_in(&self, now: Instant) -> Option<Duration> {
        self.asking.due_in(now)
    }
}
