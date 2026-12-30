//! "Channels" tab of the administration menu (F13, F26, F57, F73, F119, F236):
//! its forms, translated into requests; the moves are in [`super::moves`].

use disvoice_protocol::{CategoryName, ChannelName, ChannelType, ClientMessage};

use super::super::super::command::Command;
use super::super::super::field_text::FieldText;
use super::super::super::intent::{AdminChannelIntent, AdminTarget};
use super::super::super::panels::admin::Pending;
use super::super::super::view::ChannelKindView;
use super::super::{playback_admin, transfers::channel_files, video_admin};
use super::{Form, Request, command, moves};
use crate::i18n::{AdminAction, AdminLabel};
use crate::state::ServerState;

/// An action of the tab: what it sends, if anything.
pub(super) fn act(
    mut form: Form<'_>,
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
        AdminChannelIntent::StartRename(target) => {
            start_rename(&mut form, target, state);
            None
        }
        AdminChannelIntent::Delete(target) => {
            form.panel.pending = name_of(state, target).map(|_| Pending::Delete(target));
            None
        }
        AdminChannelIntent::CreateCategory => create_category(form),
        AdminChannelIntent::CreateChannel => create_channel(form, state),
        AdminChannelIntent::ConfirmRename => rename(form),
        AdminChannelIntent::Move(target, step) => moves::move_target(state, target, step),
        AdminChannelIntent::MoveToCategory(channel, category) => {
            moves::move_to_category(state, channel, category)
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
        | AdminChannelIntent::StartRename(_)
        | AdminChannelIntent::ConfirmRename
        | AdminChannelIntent::Move(..)
        | AdminChannelIntent::MoveToCategory(..)
        | AdminChannelIntent::Delete(_)
        | AdminChannelIntent::SetChannelFiles(..) => return None,
    };
    Some(request)
}

/// The current name goes into the field, unless what it names is gone.
fn start_rename(form: &mut Form<'_>, target: AdminTarget, state: &ServerState) {
    form.panel.channels.rename =
        name_of(state, target).map(|name| (target, FieldText::written(&name, form.revisions)));
}

fn create_category(mut form: Form<'_>) -> Option<Request> {
    let Ok(name) = CategoryName::new(form.panel.channels.new_category.text().trim()) else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    form.panel.channels.new_category.write("", form.revisions);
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

fn rename(mut form: Form<'_>) -> Option<Request> {
    let (target, text) = form.panel.channels.rename.as_ref()?;
    let text = text.text().trim();
    let message = match *target {
        AdminTarget::Category(category_id) => {
            CategoryName::new(text).map(|name| ClientMessage::RenameCategory { category_id, name })
        }
        AdminTarget::Channel(channel_id) => {
            ChannelName::new(text).map(|name| ClientMessage::RenameChannel { channel_id, name })
        }
    };
    let Ok(message) = message else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    form.panel.channels.rename = None;
    Some((message, AdminAction::Rename))
}

/// Current name of a category or a channel; `None` if it no longer exists.
fn name_of(state: &ServerState, target: AdminTarget) -> Option<String> {
    match target {
        AdminTarget::Category(id) => state
            .categories()
            .iter()
            .find(|category| category.id == id)
            .map(|category| category.name.to_string()),
        AdminTarget::Channel(id) => state
            .channels()
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| channel.name.to_string()),
    }
}
