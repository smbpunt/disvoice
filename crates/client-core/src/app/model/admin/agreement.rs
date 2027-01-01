//! Changes that the server may ask an agreement for (F596, F609, F614): it
//! refuses them with what they would do, the page asks, and "yes" sends the
//! same request again with the identifier of what was shown. Nothing is worked
//! out here: if the change would by now do something else, the server asks
//! again and the window says so.

use disvoice_protocol::{ClientMessage, ErrorCode, ImpactId, RoleRequest, SettingsRequest};

use super::super::super::command::Command;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::{AdminPanel, Question};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::moves::{self, ChannelOrder};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// A change sent, kept to send it again once agreed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) request: ClientMessage,
    /// Its name, to explain a refusal.
    pub(crate) action: AdminAction,
}

/// Where a request carries the agreement; `None` for those that never ask one.
fn slot(request: &mut ClientMessage) -> Option<&mut Option<ImpactId>> {
    if let ClientMessage::MoveChannel { confirmed, .. }
    | ClientMessage::DeleteCategory { confirmed, .. } = request
    {
        return Some(confirmed);
    }
    if let ClientMessage::Roles(request) = request {
        return match request {
            RoleRequest::SetRoleParent { confirmed, .. }
            | RoleRequest::DeleteRole { confirmed, .. } => Some(confirmed),
            RoleRequest::CreateRole { .. }
            | RoleRequest::RenameRole { .. }
            | RoleRequest::SetRoleColor { .. }
            | RoleRequest::SetRoleRight { .. }
            | RoleRequest::MoveRole { .. }
            | RoleRequest::GrantRole { .. }
            | RoleRequest::RevokeRole { .. } => None,
        };
    }
    if let ClientMessage::Settings(request) = request {
        return match request {
            SettingsRequest::SetSetting { confirmed, .. }
            | SettingsRequest::ResetSetting { confirmed, .. }
            | SettingsRequest::ResetSettings { confirmed, .. } => Some(confirmed),
            SettingsRequest::FetchSettings { .. } | SettingsRequest::ExplainAccess { .. } => None,
        };
    }
    None
}

impl Change {
    /// This request as a change; `None` if the server never asks an agreement
    /// for it.
    pub(super) fn of(request: &ClientMessage, action: AdminAction) -> Option<Self> {
        let mut request = request.clone();
        slot(&mut request)?;
        Some(Self { request, action })
    }

    /// Is it the same change, whatever the agreement it carries?
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        let bare = |change: &Self| {
            let mut request = change.request.clone();
            if let Some(confirmed) = slot(&mut request) {
                *confirmed = None;
            }
            request
        };
        bare(self) == bare(other)
    }

    /// Was it already sent with an agreement?
    fn was_agreed(&mut self) -> bool {
        slot(&mut self.request).is_some_and(|confirmed| confirmed.is_some())
    }

    /// The same change, agreed to.
    fn agreed(mut self, impact: ImpactId) -> Self {
        if let Some(confirmed) = slot(&mut self.request) {
            *confirmed = Some(impact);
        }
        self
    }
}

/// "Yes" to the question shown: its change leaves again with the agreement. A
/// question gone or replaced since sends nothing.
pub(super) fn agree(
    panel: &mut AdminPanel,
    impact: ImpactId,
    state: &ServerState,
) -> Option<Change> {
    let shown = panel.question.as_ref()?;
    if shown.impact.id != impact {
        return None;
    }
    let question = panel.end_question()?;
    let mut change = question.change.agreed(impact);
    if let Some(asked) = &question.order {
        moves::leaves_again(&mut panel.channels, (asked, state), &mut change.request);
    }
    Some(change)
}

impl AppModel {
    /// The server refused a change: it asks for an agreement, over the page
    /// that sent it, or the refusal is said.
    pub(in super::super) fn change_refused(
        &mut self,
        server: ServerId,
        mut change: Change,
        error: RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.change_not_applied(server, &change.request);
        let panel = match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => Some(panel),
            Some(_) | None => None,
        };
        match (panel, error) {
            (Some(panel), RequestError::Rejected(ErrorCode::ConfirmationRequired { impact })) => {
                // Nothing moved: the row is where it was, and its arrows start
                // again from there.
                panel.channels.moving = None;
                panel.ask(Question {
                    order: states.state(server).map(ChannelOrder::of),
                    renewed: change.was_agreed(),
                    change,
                    impact: *impact,
                });
                self.settle_menus(states);
                self.settle_gestures(states)
            }
            (_, error) => {
                self.admin_failed(server, change.action, &error);
                Vec::new()
            }
        }
    }
}
