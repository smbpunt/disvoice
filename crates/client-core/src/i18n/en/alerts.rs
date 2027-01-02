//! Bandeaux des actions d'un admin, en anglais.

use disvoice_protocol::BanExpiry;

use crate::i18n::Lang;
use crate::i18n::alerts::AlertText;

pub(crate) fn text(text: &AlertText) -> String {
    match text {
        AlertText::Kicked(server) => {
            format!("A moderator on “{server}” kicked you from the server")
        }
        AlertText::Banned(server, BanExpiry::Permanent, _) => {
            format!("A moderator on “{server}” banned you permanently")
        }
        AlertText::Banned(server, BanExpiry::Until { at }, zone) => format!(
            "A moderator on “{server}” banned you until {}",
            zone.format_in(*at, Lang::En)
        ),
        AlertText::Moved { server, channel } => {
            format!("A moderator on “{server}” moved you to “{channel}”")
        }
        AlertText::Removed(server) => {
            format!("A moderator on “{server}” removed you from the voice channel")
        }
        AlertText::LeftVoice(server) => {
            format!("The server “{server}” removed you from the voice channel")
        }
        AlertText::ChannelClosed { server, channel } => {
            format!("You no longer see the channel “{channel}” of “{server}”")
        }
        AlertText::Restricted { server, channel } => format!(
            "You no longer see the channel “{channel}” of “{server}”: you were removed from voice"
        ),
        AlertText::Muted(server) => {
            format!("A moderator on “{server}” muted your mic: only a moderator can unmute it")
        }
        AlertText::Unmuted(server) => format!("A moderator on “{server}” unmuted your mic"),
        AlertText::ShareStopped(server) => {
            format!("A moderator on “{server}” stopped your screen share")
        }
        AlertText::Promoted(server) => format!("An admin on “{server}” made you an admin"),
        AlertText::Demoted(server) => {
            format!("An admin on “{server}” removed your admin role")
        }
        AlertText::NicknameChanged(nickname) => {
            format!("A moderator changed your nickname to {nickname}.")
        }
        AlertText::TaglineCleared => "A moderator cleared your tagline.".to_owned(),
        AlertText::LinkRemoved => "A moderator removed a link from your profile.".to_owned(),
        AlertText::ProfileChanged => "A moderator changed your profile.".to_owned(),
        AlertText::AvatarRemoved => "A moderator removed your profile picture.".to_owned(),
        AlertText::LinkPreviewRemoved => {
            "A moderator removed the preview of one of your messages.".to_owned()
        }
    }
}
