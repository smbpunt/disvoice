//! A refusal told to the admins, after they confirmed an action in the
//! bot's channel (F94): what happened, in plain words, without the
//! instructions meant for the LLM ([`explain`](super::explain)). Pure
//! functions.

use disvoice_protocol::ErrorCode;

use super::link::LinkError;
use crate::servers::ConnectionStatus;

/// A request the server refused, told twice: to the LLM, with what to do
/// next, and to the admins, without any instruction for the LLM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// For the LLM: why, and what to do next.
    pub for_llm: String,
    /// For the admins: what happened.
    pub for_admins: String,
}

/// Why a request failed, for the admins.
pub(crate) fn for_admins(error: &LinkError) -> String {
    match error {
        LinkError::Rejected(code) => rejected(code),
        LinkError::Unavailable(status) => match status {
            ConnectionStatus::Connecting
            | ConnectionStatus::Connected
            | ConnectionStatus::Reconnecting { .. } => {
                "le bot n'est pas connecté au serveur pour l'instant. Rien n'a été fait.".to_owned()
            }
            ConnectionStatus::Stopped(_) => {
                "le bot n'est plus connecté au serveur. Rien n'a été fait.".to_owned()
            }
        },
        LinkError::Interrupted => {
            "la connexion au serveur a été coupée avant la réponse : l'action a pu être faite \
             ou non."
                .to_owned()
        }
        LinkError::NoResponse => {
            "le serveur a accepté la demande sans envoyer sa réponse : l'action a pu être \
             faite ou non."
                .to_owned()
        }
    }
}

fn rejected(code: &ErrorCode) -> String {
    let text = match code {
        ErrorCode::Forbidden => "l'identité du bot n'est pas admin du serveur",
        ErrorCode::DeletionsNotAllowed => "le serveur a refusé la suppression",
        ErrorCode::ConfigConflict { .. } => "la configuration du serveur a changé depuis le plan",
        ErrorCode::InvalidConfig { .. } => "le serveur juge cette configuration invalide",
        ErrorCode::ConfigTooLarge => "la configuration est trop grande",
        ErrorCode::NotFound => "élément introuvable (déjà supprimé, ou utilisateur parti)",
        ErrorCode::InvalidState => "action impossible dans l'état actuel du serveur",
        ErrorCode::RoleCycle => "ce rôle hérite déjà des droits de celui-ci",
        ErrorCode::ConfirmationRequired { .. } => "ce changement demande une confirmation",
        ErrorCode::ChannelWouldOpen => "des rôles qui ne voient pas ce canal le verraient",
        ErrorCode::HoldsHiddenChannel => "la catégorie contient un canal que le bot ne voit pas",
        ErrorCode::ChannelWouldBeHidden => "le bot ne verrait pas ce canal",
        ErrorCode::Internal => "erreur interne du serveur",
        ErrorCode::UnsupportedRequest => {
            "ce serveur ne connaît pas cette action : il doit être mis à jour"
        }
        ErrorCode::Unknown => {
            "le serveur a refusé, pour une raison que le bot ne connaît pas : il faut mettre le \
             bot à jour"
        }
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::NicknameTaken
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::InvalidAdminToken
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::StorageQuotaReached { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::DirectUnavailable
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ConversationFull
        | ErrorCode::ConversationLimitReached
        | ErrorCode::BlockLimitReached
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge
        | ErrorCode::TotalQuotaLocked => "refus inattendu du serveur",
    };
    format!("{text}. Rien n'a été fait.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No instruction meant for the LLM reaches the admins.
    #[test]
    fn refusals_carry_no_instruction_for_the_llm() {
        let errors = [
            LinkError::Rejected(ErrorCode::DeletionsNotAllowed),
            LinkError::Rejected(ErrorCode::Forbidden),
            LinkError::Rejected(ErrorCode::NotFound),
            LinkError::Interrupted,
            LinkError::NoResponse,
        ];
        for error in errors {
            let text = for_admins(&error);
            for word in ["allow_deletions", "rappeler", "réessayer", "read_", "plan_"] {
                assert!(!text.contains(word), "{error:?}: {text}");
            }
        }
        assert_eq!(
            for_admins(&LinkError::Rejected(ErrorCode::DeletionsNotAllowed)),
            "le serveur a refusé la suppression. Rien n'a été fait."
        );
        // F622: an action the server does not know, then an unknown refusal.
        let unsupported = for_admins(&LinkError::Rejected(ErrorCode::UnsupportedRequest));
        assert!(unsupported.contains("mis à jour"), "{unsupported}");
        let unknown = for_admins(&LinkError::Rejected(ErrorCode::Unknown));
        assert_ne!(unsupported, unknown);
    }
}
