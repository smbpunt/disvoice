//! "Channels" tab of the administration menu (F13, F580 to F583, F611):
//! its forms, translated into requests; the moves are in [`super::moves`].

use disvoice_protocol::{CategoryName, ChannelName, ChannelType, ClientMessage, SettingValue};

use super::super::super::command::Command;
use super::super::super::field_text::FieldText;
use super::super::super::intent::{AdminChannelIntent, AdminTarget};
use super::super::super::view::ChannelKindView;
use super::{Form, Request, command, moves, scope_settings};
use crate::i18n::{AdminAction, AdminLabel};
use crate::state::ServerState;

/// An action of the tab: what it sends, if anything.
pub(super) fn act(
    form: Form<'_>,
    action: AdminChannelIntent,
    state: &ServerState,
) -> Option<Command> {
    let server = form.panel.server;
    let request = match action {
        AdminChannelIntent::SetNewChannelKind(kind) => {
            form.panel.channels.new_kind = kind;
            None
        }
        AdminChannelIntent::SetNewChannelCategory(category) => {
            form.panel.channels.new_parent = category;
            None
        }
        AdminChannelIntent::NewCategory => {
            let name = &mut form.panel.channels.new_category;
            name.get_or_insert_with(|| FieldText::written("", form.revisions));
            None
        }
        AdminChannelIntent::CancelCategory => {
            form.panel.channels.new_category = None;
            None
        }
        AdminChannelIntent::OpenSettings(scope) => {
            let shown = scope_settings::shown(scope, state);
            form.panel.show_settings(shown.then_some(scope));
            None
        }
        AdminChannelIntent::CloseSettings => {
            form.panel.show_settings(None);
            None
        }
        AdminChannelIntent::ShowPane(pane) => {
            form.panel.show_pane(pane);
            None
        }
        AdminChannelIntent::Delete(target) => Some(deletion(target)),
        AdminChannelIntent::CreateCategory => create_category(form),
        AdminChannelIntent::CreateChannel => create_channel(form, state),
        AdminChannelIntent::Lift => None,
        AdminChannelIntent::Drop(moved, spot) => {
            moves::drop_at(&mut form.panel.channels, state, (moved, spot))
        }
        AdminChannelIntent::Push(moved, arrow) => {
            moves::push(&mut form.panel.channels, state, (moved, arrow))
        }
        AdminChannelIntent::Set(scope, value) => Some(scope_settings::set(scope, value)),
        AdminChannelIntent::SetRole(scope, action, role, ticked) => {
            let open = form.panel.channels.settings.as_ref();
            open.filter(|open| open.scope() == scope).and_then(|open| {
                let roles = scope_settings::with_role(open, state, (action, role, ticked))?;
                let value = SettingValue::Allowed { action, roles };
                Some(scope_settings::set(scope, value))
            })
        }
        AdminChannelIntent::Reset(scope, key) => Some(scope_settings::reset(scope, key)),
        AdminChannelIntent::ResetAll(scope) => Some(scope_settings::reset_all(scope)),
    };
    request.map(|request| command(server, request))
}

/// What the second press of a trash sends (F574, F580).
fn deletion(target: AdminTarget) -> Request {
    match target {
        AdminTarget::Category(category_id) => (
            ClientMessage::DeleteCategory {
                category_id,
                confirmed: None,
            },
            AdminAction::DeleteCategory,
        ),
        AdminTarget::Channel(channel_id) => (
            ClientMessage::DeleteChannel { channel_id },
            AdminAction::DeleteChannel,
        ),
    }
}

/// The name typed becomes a category, and its field closes (F582).
fn create_category(mut form: Form<'_>) -> Option<Request> {
    let typed = form.panel.channels.new_category.as_ref()?;
    let Ok(name) = CategoryName::new(typed.text().trim()) else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    form.panel.channels.new_category = None;
    Some((
        ClientMessage::CreateCategory { name },
        AdminAction::CreateCategory,
    ))
}

fn create_channel(mut form: Form<'_>, state: &ServerState) -> Option<Request> {
    let Ok(name) = ChannelName::new(form.panel.channels.new_channel.text().trim()) else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    let panel = form.panel;
    let category_id = panel
        .channels
        .new_parent
        .filter(|id| state.categories().iter().any(|category| category.id == *id));
    let channel_type = match panel.channels.new_kind {
        ChannelKindView::Text => ChannelType::Text,
        ChannelKindView::Voice => ChannelType::Voice,
    };
    panel.channels.new_channel.write("", form.revisions);
    let message = ClientMessage::CreateChannel {
        category_id,
        name,
        channel_type,
    };
    Some((message, AdminAction::CreateChannel))
}
