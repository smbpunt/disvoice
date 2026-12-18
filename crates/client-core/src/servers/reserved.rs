//! Messages that only the manager sends, and that `submit` refuses.

use disvoice_protocol::ClientMessage;

/// Messages that only the manager sends: authentication and voice
/// (F07 and renegotiation depend on them).
pub(super) fn is_reserved(message: &ClientMessage) -> bool {
    match message {
        ClientMessage::Auth { .. }
        | ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SetSelfVoice { .. }
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. } => true,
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
        | ClientMessage::WatchShare { .. }
        | ClientMessage::UnwatchShare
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
        | ClientMessage::GetConfig
        | ClientMessage::PlanConfig { .. }
        | ClientMessage::ApplyConfig { .. }
        | ClientMessage::Files(_)
        | ClientMessage::Profile(_) => false,
    }
}
