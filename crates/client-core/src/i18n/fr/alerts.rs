//! Bandeaux des actions d'un admin, en français (tableau du § 2 de
//! `docs/v1.3/spec.md`, mot pour mot).

use disvoice_protocol::BanExpiry;

use crate::i18n::Lang;
use crate::i18n::alerts::AlertText;

pub(crate) fn text(text: &AlertText) -> String {
    match text {
        AlertText::Kicked(server) => format!("Un admin de « {server} » vous a expulsé du serveur"),
        AlertText::Banned(server, BanExpiry::Permanent, _) => {
            format!("Un admin de « {server} » vous a banni définitivement")
        }
        AlertText::Banned(server, BanExpiry::Until { at }, zone) => format!(
            "Un admin de « {server} » vous a banni jusqu'au {}",
            zone.format_in(*at, Lang::Fr)
        ),
        AlertText::Moved { server, channel } => {
            format!("Un admin de « {server} » vous a déplacé dans « {channel} »")
        }
        AlertText::Removed(server) => {
            format!("Un admin de « {server} » vous a sorti du canal vocal")
        }
        AlertText::ChannelClosed { server, channel } => {
            format!("Vous ne voyez plus le canal « {channel} » de « {server} »")
        }
        AlertText::Restricted { server, channel } => format!(
            "Vous ne voyez plus le canal « {channel} » de « {server} » : vous avez quitté son vocal"
        ),
        AlertText::Muted(server) => {
            format!("Un admin de « {server} » a coupé votre micro : seul un admin peut le rétablir")
        }
        AlertText::Unmuted(server) => format!("Un admin de « {server} » a rétabli votre micro"),
        AlertText::ShareStopped(server) => {
            format!("Un admin de « {server} » a arrêté votre partage d'écran")
        }
        AlertText::Promoted(server) => format!("Un admin de « {server} » vous a nommé admin"),
        AlertText::Demoted(server) => {
            format!("Un admin de « {server} » vous a retiré le rôle admin")
        }
        AlertText::NicknameChanged(nickname) => {
            format!("Un admin a changé votre pseudo en {nickname}.")
        }
        AlertText::TaglineCleared => "Un admin a supprimé votre accroche.".to_owned(),
        AlertText::LinkRemoved => "Un admin a retiré un lien de votre profil.".to_owned(),
        AlertText::AvatarRemoved => "Un admin a retiré votre photo de profil.".to_owned(),
        AlertText::LinkPreviewRemoved => {
            "Un admin a retiré l'aperçu d'un de vos messages.".to_owned()
        }
    }
}
