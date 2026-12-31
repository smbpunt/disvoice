//! Handling of the messages of an authenticated session.
//!
//! The `match` is exhaustive and without wildcard: a new protocol message
//! forces a decision here about its handling.

use std::net::IpAddr;

use disvoice_protocol::{
    AdminToken, ClientMessage, ConfigRequest, ErrorCode, PriorityRequest, RequestId, UserId,
};

use super::{Context, internal};
use crate::auth::admin_token::{RedeemError, redeem};
use crate::chat::{pins, reactions, search};
use crate::layout;
use crate::rights::SessionKey;
use crate::view::Effect;
use crate::voice::priority_requests as priority;
use crate::voice::requests as voice;
use crate::voice::video_requests as video;
use crate::voice::{Participant, VideoId};
use crate::{administration, attenuation, chat, files, moderation, provisioning, server_theme};

/// Whose session it is. Never what they may do: their roles are read where it
/// is judged, in the database or in the table of the rights.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caller {
    /// User of the session.
    pub(crate) user_id: UserId,
    /// Number of the session in the registry.
    pub(crate) serial: u64,
    /// Server address as seen by the client (announced ICE candidate).
    pub(crate) local_ip: IpAddr,
}

impl Caller {
    /// Session of the caller, owner of its uploads (F233).
    pub(crate) fn session(self) -> SessionKey {
        SessionKey {
            user: self.user_id,
            serial: self.serial,
        }
    }

    /// Session of the caller, as seen by voice.
    pub(crate) fn participant(self) -> Participant {
        Participant {
            user: self.user_id,
            serial: self.serial,
        }
    }
}

/// Handles a message; an error is returned to the client with the number of
/// its request.
pub(crate) async fn dispatch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    message: ClientMessage,
) -> Result<(), ErrorCode> {
    match message {
        ClientMessage::Auth(_) => Err(ErrorCode::AlreadyAuthenticated),
        ClientMessage::RedeemAdminToken { token } => {
            redeem_admin_token(context, caller, token).await
        }
        message @ (ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetChannelShare { .. }
        | ClientMessage::SetChannelFormatting { .. }) => {
            layout::handle(context, caller, message).await
        }
        ClientMessage::JoinVoice {
            channel_id,
            self_voice,
        } => voice::join(context, caller, channel_id, self_voice).await,
        ClientMessage::LeaveVoice => voice::leave(context, caller).await,
        ClientMessage::SetSelfVoice { state } => voice::self_voice(context, caller, state).await,
        ClientMessage::SdpOffer { session, sdp } => {
            voice::offer(context, caller, session, sdp).await
        }
        ClientMessage::SdpAnswer { session, sdp } => {
            voice::answer(context, caller, session, sdp).await
        }
        ClientMessage::IceCandidate { session, candidate } => {
            voice::candidate(context, caller, session, candidate).await
        }
        ClientMessage::SetSpeaking { state } => voice::speaking(context, caller, state).await,
        ClientMessage::ServerMute { user_id, state } => {
            moderation::server_mute(context, caller, user_id, state).await
        }
        ClientMessage::MoveVoice {
            user_id,
            channel_id,
        } => voice::move_user(context, caller, user_id, channel_id).await,
        ClientMessage::RemoveFromVoice { user_id } => {
            voice::remove_user(context, caller, user_id).await
        }
        ClientMessage::StartShare { source, audio } => {
            video::start_share(context, caller, source, audio).await
        }
        ClientMessage::StopShare { user_id, reason } => {
            video::stop(context, caller, VideoId::share(user_id), reason).await
        }
        ClientMessage::SendMessage {
            channel_id,
            content,
            reply_to,
        } => chat::send(context, caller, channel_id, content, reply_to).await,
        ClientMessage::EditMessage {
            message_id,
            body,
            remove_attachments,
        } => chat::edit(context, caller, message_id, body, remove_attachments).await,
        ClientMessage::DeleteMessage { message_id } => {
            chat::delete(context, caller, message_id).await
        }
        ClientMessage::FetchHistory { channel_id, anchor } => {
            chat::history(context, caller, channel_id, anchor).await
        }
        ClientMessage::MarkRead {
            channel_id,
            message_id,
        } => chat::mark_read(context, caller, channel_id, message_id).await,
        ClientMessage::AddReaction { message_id, emoji } => {
            reactions::add(context, caller, message_id, emoji).await
        }
        ClientMessage::RemoveReaction { message_id, emoji } => {
            reactions::remove(context, caller, message_id, emoji).await
        }
        ClientMessage::ClearReaction { message_id, emoji } => {
            reactions::clear(context, caller, message_id, emoji).await
        }
        ClientMessage::FetchReactors { message_id, emoji } => {
            reactions::reactors(context, caller, message_id, emoji).await
        }
        ClientMessage::PinMessage { message_id } => {
            pins::pin_message(context, caller, message_id).await
        }
        ClientMessage::UnpinMessage { message_id } => {
            pins::unpin_message(context, caller, message_id).await
        }
        ClientMessage::FetchPins { channel_id, before } => {
            pins::fetch_pins(context, caller, channel_id, before).await
        }
        ClientMessage::SearchMessages {
            scope,
            query,
            before,
        } => search::search_messages(context, caller, scope, query, before).await,
        ClientMessage::Kick { user_id } => moderation::kick(context, caller, user_id).await,
        ClientMessage::Ban { user_id, duration } => {
            moderation::ban(context, caller, user_id, duration).await
        }
        ClientMessage::Unban { public_key } => moderation::unban(context, caller, public_key).await,
        ClientMessage::Roles(request) => crate::roles::handle(context, caller, request).await,
        ClientMessage::SetServerName { name } => {
            administration::set_server_name(context, caller, name).await
        }
        ClientMessage::SetServerPassword { password } => {
            administration::set_server_password(context, caller, password).await
        }
        ClientMessage::Config(ConfigRequest::GetConfig) => {
            provisioning::get_config(context, caller).await
        }
        ClientMessage::Config(ConfigRequest::PlanConfig {
            toml,
            base_revision,
        }) => provisioning::plan_config(context, caller, toml, base_revision).await,
        ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml,
            base_revision,
            deletions,
        }) => provisioning::apply_config(context, caller, toml, base_revision, deletions).await,
        ClientMessage::Files(request) => files::handle(context, caller, request_id, request).await,
        ClientMessage::Profile(request) => {
            crate::profile::handle(context, caller, request_id, request).await
        }
        ClientMessage::Direct(request) => {
            crate::direct::handle(context, caller, request_id, request).await
        }
        ClientMessage::LinkPreview(request) => {
            crate::link_preview::handle(context, caller, request).await
        }
        ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state }) => {
            priority::set(context, caller, state).await
        }
        ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { percent }) => {
            attenuation::set(context, caller, percent).await
        }
        ClientMessage::Video(request) => video::handle(context, caller, request).await,
        ClientMessage::Theme(request) => {
            server_theme::handle(context, caller, request_id, request).await
        }
        ClientMessage::Playback(request) => {
            crate::playback::handle(context, caller, request_id, request).await
        }
        ClientMessage::Members(request) => {
            crate::members::handle(context, caller, request_id, request).await
        }
    }
}

/// F42: the first to enter the token becomes admin.
async fn redeem_admin_token(
    context: &Context,
    caller: Caller,
    token: AdminToken,
) -> Result<(), ErrorCode> {
    let user_id = caller.user_id;
    let now = context.clock.now();
    let result = context
        .database
        .call(move |store| {
            let before = store.powers_now(user_id)?;
            redeem(store, user_id, &token, now)?;
            Ok(match before.is_admin() {
                true => Effect::Unchanged,
                false => Effect::Changed,
            })
        })
        .await
        .map_err(internal)?;
    match result {
        Ok(effect) => {
            tracing::info!("user {user_id} became admin through the first-start token");
            crate::view::follow_role(context, user_id, effect).await
        }
        Err(RedeemError::Invalid) => Err(ErrorCode::InvalidAdminToken),
        Err(RedeemError::Store(error)) => Err(internal(error)),
    }
}
