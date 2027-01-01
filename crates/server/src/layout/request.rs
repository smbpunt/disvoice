//! Translation of protocol messages into layout changes.

use disvoice_protocol::{ClientMessage, ConfigRequest, ImpactId};

use super::plan::LayoutEdit;

impl LayoutEdit {
    /// Change carried by a layout message, with the agreement that comes with
    /// it if its kind may need one; `None` for any other message.
    pub(crate) fn from_message(message: ClientMessage) -> Option<(LayoutEdit, Option<ImpactId>)> {
        let mut agreement = None;
        let edit = match message {
            ClientMessage::CreateCategory { name } => LayoutEdit::CreateCategory { name },
            ClientMessage::RenameCategory { category_id, name } => {
                LayoutEdit::RenameCategory { category_id, name }
            }
            ClientMessage::MoveCategory {
                category_id,
                position,
            } => LayoutEdit::MoveCategory {
                category_id,
                position,
            },
            ClientMessage::DeleteCategory {
                category_id,
                confirmed,
            } => {
                agreement = confirmed;
                LayoutEdit::DeleteCategory { category_id }
            }
            ClientMessage::CreateChannel {
                category_id,
                name,
                channel_type,
            } => LayoutEdit::CreateChannel {
                category_id,
                name,
                channel_type,
            },
            ClientMessage::RenameChannel { channel_id, name } => {
                LayoutEdit::RenameChannel { channel_id, name }
            }
            ClientMessage::MoveChannel {
                channel_id,
                category_id,
                position,
                confirmed,
            } => {
                agreement = confirmed;
                LayoutEdit::MoveChannel {
                    channel_id,
                    category_id,
                    position,
                }
            }
            ClientMessage::DeleteChannel { channel_id } => LayoutEdit::DeleteChannel { channel_id },
            ClientMessage::Auth(_)
            | ClientMessage::RedeemAdminToken { .. }
            | ClientMessage::JoinVoice { .. }
            | ClientMessage::LeaveVoice
            | ClientMessage::SetSelfVoice { .. }
            | ClientMessage::SdpOffer { .. }
            | ClientMessage::SdpAnswer { .. }
            | ClientMessage::IceCandidate { .. }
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
            | ClientMessage::Profile(_)
            | ClientMessage::Direct(_)
            | ClientMessage::LinkPreview(_)
            | ClientMessage::Priority(_)
            | ClientMessage::Video(_)
            | ClientMessage::Theme(_)
            | ClientMessage::Playback(_)
            | ClientMessage::Members(_) => return None,
        };
        Some((edit, agreement))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{ChannelId, Position};

    #[test]
    fn only_layout_messages_become_edits() {
        let channel_id = ChannelId::new(3).unwrap();
        let confirmed = Some(ImpactId::from_bytes([7; 32]));
        let message = ClientMessage::MoveChannel {
            channel_id,
            category_id: None,
            position: Position(1),
            confirmed,
        };
        let edit = LayoutEdit::MoveChannel {
            channel_id,
            category_id: None,
            position: Position(1),
        };
        assert_eq!(LayoutEdit::from_message(message), Some((edit, confirmed)));
        assert_eq!(LayoutEdit::from_message(ClientMessage::LeaveVoice), None);
    }
}
