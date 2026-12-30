//! Messages that only the manager sends, and that `submit` refuses.

use disvoice_protocol::{ClientMessage, ConfigRequest, ProfileRequest};

/// Messages that only the manager sends: authentication, voice (F07 and
/// renegotiation depend on them) and the status, which follows the status
/// of the moment ([`super::ServerManager::set_status`]).
pub(super) fn is_reserved(message: &ClientMessage) -> bool {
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
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetChannelShare { .. }
        | ClientMessage::SetChannelFormatting { .. }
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
        | ClientMessage::SetRole { .. }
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
