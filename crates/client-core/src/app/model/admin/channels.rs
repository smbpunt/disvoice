//! "Channels" tab of the administration menu (F13, F26, F57, F73, F119, F236):
//! its forms, translated into requests; the moves are in [`super::moves`].

use disvoice_protocol::{CategoryName, ChannelName, ChannelType, ClientMessage};

use super::super::super::command::Command;
use super::super::super::field_text::FieldText;
use super::super::super::intent::{AdminChannelIntent, AdminTarget};
use super::super::super::view::ChannelKindView;
use super::super::{playback_admin, transfers::channel_files, video_admin};
use super::{Form, Request, command, moves};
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
        AdminChannelIntent::OpenSettings(channel) => {
            let exists = state.channel(channel).is_some();
            form.panel.show_settings(exists.then_some(channel));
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
        AdminChannelIntent::SetChannelFiles(channel, files) => {
            return Some(channel_files::request(server, channel, files));
        }
        AdminChannelIntent::SetChannelBitrate(..)
        | AdminChannelIntent::SetChannelHistory(..)
        | AdminChannelIntent::SetChannelAudience(..)
        | AdminChannelIntent::SetChannelShare(..)
        | AdminChannelIntent::SetChannelWebcam(..)
        | AdminChannelIntent::SetChannelPlayback(..)
        | AdminChannelIntent::SetChannelFormatting(..) => setting(action),
    };
    request.map(|request| command(server, request))
}

/// One setting of a channel, at its new value; `None` for any other action.
fn setting(action: AdminChannelIntent) -> Option<Request> {
    let request = match action {
        AdminChannelIntent::SetChannelBitrate(channel_id, bitrate) => (
            ClientMessage::SetChannelBitrate {
                channel_id,
                bitrate,
            },
            AdminAction::Bitrate,
        ),
        AdminChannelIntent::SetChannelHistory(channel_id, history) => (
            ClientMessage::SetChannelHistory {
                channel_id,
                history,
            },
            AdminAction::History,
        ),
        AdminChannelIntent::SetChannelAudience(channel_id, audience) => (
            ClientMessage::SetChannelAudience {
                channel_id,
                audience,
            },
            AdminAction::Audience,
        ),
        AdminChannelIntent::SetChannelShare(channel_id, share) => (
            ClientMessage::SetChannelShare { channel_id, share },
            AdminAction::SharePolicy,
        ),
        AdminChannelIntent::SetChannelWebcam(channel, policy) => {
            video_admin::channel_webcam(channel, policy)
        }
        AdminChannelIntent::SetChannelPlayback(channel, policy) => {
            playback_admin::channel_right(channel, policy)
        }
        AdminChannelIntent::SetChannelFormatting(channel_id, formatting) => (
            ClientMessage::SetChannelFormatting {
                channel_id,
                formatting,
            },
            AdminAction::Formatting,
        ),
        AdminChannelIntent::CreateCategory
        | AdminChannelIntent::SetNewChannelKind(_)
        | AdminChannelIntent::SetNewChannelCategory(_)
        | AdminChannelIntent::CreateChannel
        | AdminChannelIntent::NewCategory
        | AdminChannelIntent::CancelCategory
        | AdminChannelIntent::OpenSettings(_)
        | AdminChannelIntent::CloseSettings
        | AdminChannelIntent::Lift
        | AdminChannelIntent::Drop(..)
        | AdminChannelIntent::Push(..)
        | AdminChannelIntent::Delete(_)
        | AdminChannelIntent::SetChannelFiles(..) => return None,
    };
    Some(request)
}

/// What the second press of a trash sends (F574, F580).
fn deletion(target: AdminTarget) -> Request {
    match target {
        AdminTarget::Category(category_id) => (
            ClientMessage::DeleteCategory { category_id },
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
