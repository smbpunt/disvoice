//! "Channels" tab of the administration menu (F13, F26, F57, F199):
//! its forms, translated into requests; the moves are in [`super::moves`].

use disvoice_protocol::{
    CategoryName, ChannelId, ChannelName, ChannelType, ClientMessage, SettingValue,
    SettingsRequest, SettingsScope,
};

use super::super::super::command::Command;
use super::super::super::field_text::FieldText;
use super::super::super::intent::{AdminChannelIntent, AdminTarget};
use super::super::super::view::ChannelKindView;
use super::{Form, Request, command, moves};
use crate::i18n::{AdminAction, AdminLabel};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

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
        AdminChannelIntent::OpenSettings(channel) => {
            // The settings are for the admins (F601).
            let shown = state.channel(channel).is_some() && state.may(ServerRight::Administer);
            form.panel.show_settings(shown.then_some(channel));
            None
        }
        AdminChannelIntent::CloseSettings => {
            form.panel.show_settings(None);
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
        AdminChannelIntent::SetChannelBitrate(channel, bitrate) => Some(setting(
            channel,
            SettingValue::Bitrate { bitrate },
            AdminAction::Bitrate,
        )),
        AdminChannelIntent::SetChannelHistory(channel, history) => Some(setting(
            channel,
            SettingValue::History { history },
            AdminAction::History,
        )),
        AdminChannelIntent::SetChannelFormatting(channel, formatting) => Some(setting(
            channel,
            SettingValue::Formatting { formatting },
            AdminAction::Formatting,
        )),
        AdminChannelIntent::KeepChannelFiles(channel, keep_files) => Some(setting(
            channel,
            SettingValue::KeepFiles { keep_files },
            AdminAction::Retention,
        )),
        AdminChannelIntent::KeepChannelMessages(channel, keep_messages) => Some(setting(
            channel,
            SettingValue::KeepMessages { keep_messages },
            AdminAction::Retention,
        )),
    };
    request.map(|request| command(server, request))
}

/// One setting of a channel, at its new value, its own from now on.
fn setting(channel_id: ChannelId, value: SettingValue, action: AdminAction) -> Request {
    let scope = SettingsScope::Channel { channel_id };
    let request = SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    };
    (ClientMessage::Settings(request), action)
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
