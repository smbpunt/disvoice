//! Messages that are refused before they leave: those only the manager sends,
//! and those that hold a value this version does not know.

use disvoice_protocol::{ClientMessage, ConfigRequest, ProfileRequest, only_known};

use super::events::RequestError;

/// `message` if it may go. A value read as `Unknown` has no written form
/// (F622): on the connection, its failure would cut the session.
pub(super) fn sendable(message: ClientMessage) -> Result<ClientMessage, RequestError> {
    if is_reserved(&message) {
        return Err(RequestError::Reserved);
    }
    only_known(message).map_err(|_| RequestError::UnknownValue)
}

/// Messages that only the manager sends: authentication, voice (F07 and
/// renegotiation depend on them) and the status, which follows the status
/// of the moment ([`super::ServerManager::set_status`]).
fn is_reserved(message: &ClientMessage) -> bool {
    match message {
        ClientMessage::Auth(_)
        | ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SetSelfVoice { .. }
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. }
        | ClientMessage::Profile(ProfileRequest::SetStatus { .. }) => true,
        ClientMessage::RedeemAdminToken { .. }
        | ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetSpeaking { .. }
        | ClientMessage::ServerMute { .. }
        | ClientMessage::MoveVoice { .. }
        | ClientMessage::RemoveFromVoice { .. }
        | ClientMessage::StartShare { .. }
        | ClientMessage::StopShare { .. }
        | ClientMessage::SendMessage { .. }
        | ClientMessage::EditMessage { .. }
        | ClientMessage::DeleteMessage { .. }
        | ClientMessage::FetchHistory { .. }
        | ClientMessage::MarkRead { .. }
        | ClientMessage::AddReaction { .. }
        | ClientMessage::RemoveReaction { .. }
        | ClientMessage::ClearReaction { .. }
        | ClientMessage::FetchReactors { .. }
        | ClientMessage::PinMessage { .. }
        | ClientMessage::UnpinMessage { .. }
        | ClientMessage::FetchPins { .. }
        | ClientMessage::SearchMessages { .. }
        | ClientMessage::Kick { .. }
        | ClientMessage::Ban { .. }
        | ClientMessage::Unban { .. }
        | ClientMessage::Roles(_)
        | ClientMessage::Settings(_)
        | ClientMessage::SetServerName { .. }
        | ClientMessage::SetServerPassword { .. }
        | ClientMessage::Config(ConfigRequest::GetConfig)
        | ClientMessage::Config(ConfigRequest::PlanConfig { .. })
        | ClientMessage::Config(ConfigRequest::ApplyConfig { .. })
        | ClientMessage::Files(_)
        | ClientMessage::Profile(
            ProfileRequest::SetNickname { .. }
            | ProfileRequest::SetTagline { .. }
            | ProfileRequest::SetLinks { .. }
            | ProfileRequest::ClearTagline { .. }
            | ProfileRequest::RemoveLink { .. }
            | ProfileRequest::SetAvatar { .. }
            | ProfileRequest::RemoveAvatar { .. }
            | ProfileRequest::FetchProfile { .. },
        )
        | ClientMessage::Direct(_)
        | ClientMessage::LinkPreview(_)
        | ClientMessage::Priority(_)
        | ClientMessage::Video(_)
        | ClientMessage::Theme(_)
        | ClientMessage::Playback(_)
        | ClientMessage::Members(_) => false,
    }
}
