//! Refusals explained to the LLM: what the server refused, or why it
//! is unreachable, and what to do next. Pure functions.

use disvoice_protocol::{ErrorCode, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, PublicKey};

use super::link::LinkError;
use super::spec::ToolName;
use crate::connection::ConnectError;
use crate::servers::{ConnectionStatus, Outdated, RetryCause, StopReason};

/// Failure of `tool`; `public_key` is the identity of this session.
pub(crate) fn failure(tool: ToolName, error: &LinkError, public_key: PublicKey) -> String {
    let reason = match error {
        LinkError::Rejected(code) => rejection(tool, code, public_key),
        LinkError::Unavailable(status) => unavailable(status, public_key),
        LinkError::Interrupted => {
            "la connexion au serveur a été coupée avant la réponse ; l'action a pu être faite \
             ou non : vérifier (read_config, list_users, read_storage) avant de réessayer."
                .to_owned()
        }
        LinkError::NoResponse => {
            "le serveur a accepté la requête sans envoyer sa réponse ; vérifier avec \
             read_config avant de réessayer."
                .to_owned()
        }
    };
    format!("{} refusé : {reason}", tool.as_str())
}

/// Server refusal.
fn rejection(tool: ToolName, code: &ErrorCode, public_key: PublicKey) -> String {
    match code {
        ErrorCode::Forbidden => not_admin(public_key),
        ErrorCode::DeletionsNotAllowed => deletions_not_allowed(tool).to_owned(),
        ErrorCode::ConfigConflict { revision } => format!(
            "la configuration du serveur a changé depuis la révision donnée (révision \
             courante : {revision}). Rien n'a été modifié. Relire avec read_config et refaire \
             les changements sur ce nouveau texte."
        ),
        ErrorCode::InvalidConfig { line, message } => match line {
            Some(line) => format!("TOML invalide, ligne {line} : {message}. Rien n'a été modifié."),
            None => format!("TOML invalide : {message}. Rien n'a été modifié."),
        },
        ErrorCode::ConfigTooLarge => {
            "la configuration du serveur est trop grande pour être transmise.".to_owned()
        }
        ErrorCode::NotFound => not_found(tool),
        ErrorCode::RoleCycle => {
            "ce rôle a déjà les droits de celui-ci : il ne peut pas les lui donner.".to_owned()
        }
        ErrorCode::ConfirmationRequired { .. } => {
            "ce changement doit d'abord être confirmé. Rien n'a été modifié.".to_owned()
        }
        ErrorCode::ChannelWouldOpen => {
            "des rôles qui ne voient pas ce canal le verraient : seul un admin peut le faire."
                .to_owned()
        }
        ErrorCode::HoldsHiddenChannel => {
            "la catégorie contient un canal que cette identité ne voit pas.".to_owned()
        }
        ErrorCode::ChannelWouldBeHidden => {
            "cette identité ne verrait pas le canal créé ici.".to_owned()
        }
        ErrorCode::InvalidState => {
            "action impossible dans l'état courant du serveur (par exemple sur cette session \
             elle-même)."
                .to_owned()
        }
        ErrorCode::Internal => "erreur interne du serveur ; réessayer plus tard.".to_owned(),
        ErrorCode::UnsupportedRequest => {
            "ce serveur ne connaît pas cette action : il doit être mis à jour par son admin. \
             Rien n'a été fait. Ne pas réessayer avant."
                .to_owned()
        }
        ErrorCode::Unknown => unknown_refusal(),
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
        | ErrorCode::TotalQuotaLocked => format!("refus inattendu du serveur ({code:?})."),
    }
}

fn deletions_not_allowed(tool: ToolName) -> &'static str {
    match tool {
        ToolName::ApplyCleanup => {
            "un nettoyage supprime des messages ou des fichiers et allow_deletions n'est pas \
             à true. Rien n'a été supprimé. Montrer ce qui partirait (plan_cleanup) à \
             l'utilisateur ; s'il confirme, rappeler apply_cleanup avec allow_deletions à true."
        }
        ToolName::ReadConfig
        | ToolName::PlanConfig
        | ToolName::ApplyConfig
        | ToolName::ListUsers
        | ToolName::Kick
        | ToolName::Ban
        | ToolName::Unban
        | ToolName::ReadStorage
        | ToolName::PlanCleanup => {
            "ce TOML supprime des éléments (canal et son historique, catégorie, admin, \
             bannissement, ou messages et fichiers retirés par une rétention raccourcie) et \
             allow_deletions n'est pas à true. Rien n'a été appliqué. Montrer le plan \
             (plan_config) à l'utilisateur ; s'il confirme ces suppressions, rappeler \
             apply_config avec allow_deletions à true."
        }
    }
}

fn not_admin(public_key: PublicKey) -> String {
    format!(
        "cette identité n'est pas admin du serveur, qui vérifie les droits de chaque requête. \
         Pour l'autoriser, un admin ajoute sa clé publique {public_key} à la liste admins du \
         fichier de configuration du serveur (admins = [\"{public_key}\"], à côté des clés \
         déjà présentes), ou la promeut admin depuis le client. Ne pas réessayer avant."
    )
}

fn not_found(tool: ToolName) -> String {
    match tool {
        ToolName::Kick => "cet utilisateur n'est pas connecté (voir list_users).".to_owned(),
        ToolName::Ban => "utilisateur inconnu (voir list_users).".to_owned(),
        ToolName::Unban => {
            "cette clé n'est pas bannie (voir les blocs [[bans]] de read_config).".to_owned()
        }
        ToolName::PlanCleanup | ToolName::ApplyCleanup => {
            "canal ou fichier introuvable : le reprendre de read_storage (channel_id, \
             file_id) ; un fichier déjà supprimé n'y est plus."
                .to_owned()
        }
        ToolName::ReadConfig
        | ToolName::PlanConfig
        | ToolName::ApplyConfig
        | ToolName::ListUsers
        | ToolName::ReadStorage => "élément introuvable sur le serveur.".to_owned(),
    }
}

/// Server connection missing.
fn unavailable(status: &ConnectionStatus, public_key: PublicKey) -> String {
    match status {
        ConnectionStatus::Connecting | ConnectionStatus::Connected => {
            "connexion au serveur en cours ; réessayer dans un instant.".to_owned()
        }
        ConnectionStatus::Reconnecting { cause, .. } => format!(
            "pas connecté au serveur ({}), reconnexion en cours ; réessayer dans un instant.",
            retry_cause(*cause)
        ),
        ConnectionStatus::Stopped(reason) => format!(
            "plus connecté au serveur : {} Relancer ce programme une fois le problème réglé.",
            stop_reason(reason, public_key)
        ),
    }
}

fn retry_cause(cause: RetryCause) -> &'static str {
    match cause {
        RetryCause::Lost => "réseau coupé ou serveur injoignable",
        RetryCause::ServerShutdown => "serveur arrêté",
        RetryCause::ServerFull => "serveur plein",
        RetryCause::ServerBusy => "serveur occupé",
        RetryCause::RateLimited => "trop de tentatives, le serveur fait patienter",
    }
}

/// Why the connection of this program stopped, for who runs it; `public_key`
/// is its identity.
pub fn stop_reason(reason: &StopReason, public_key: PublicKey) -> String {
    match reason {
        StopReason::Removed => "connexion fermée.".to_owned(),
        StopReason::Kicked => "cette session a été expulsée par un modérateur.".to_owned(),
        StopReason::Banned(_) => format!("l'identité {public_key} est bannie du serveur."),
        StopReason::SessionReplaced => {
            "une autre connexion avec la même identité a pris la place (deux instances ?)."
                .to_owned()
        }
        StopReason::Refused(code) => connection_refused(code),
        StopReason::CertificateChanged {
            expected,
            presented,
        } => format!(
            "le certificat du serveur a changé (épinglé {expected}, présenté {presented}) : \
             possible usurpation. Vérifier l'empreinte auprès de l'admin du serveur avant \
             d'oublier l'ancienne."
        ),
        StopReason::UnsupportedVersion { outdated, server } => versions(*outdated, *server),
        StopReason::UnknownCause => {
            "le serveur a fermé la connexion, pour une raison que cette version du programme ne \
             connaît pas : mettre ce programme à jour."
                .to_owned()
        }
        StopReason::Unusable(why) => format!("adresse du serveur inutilisable ({why})."),
    }
}

/// Which side to update, when this connection failed because of the versions
/// (F623).
pub fn version_refusal(error: &ConnectError) -> Option<String> {
    match error {
        ConnectError::UnsupportedVersion { server } => Some(versions(Outdated::Server, *server)),
        ConnectError::Rejected(ErrorCode::UnsupportedVersion { server_version }) => {
            Some(versions(Outdated::Client, *server_version))
        }
        ConnectError::Rejected(_)
        | ConnectError::Io(_)
        | ConnectError::Tls(_)
        | ConnectError::CertificateChanged { .. }
        | ConnectError::InvalidHost(_)
        | ConnectError::MissingCertificate
        | ConnectError::Timeout
        | ConnectError::KnownServers(_)
        | ConnectError::Connection(_) => None,
    }
}

/// The side to update, with the protocol version of each.
fn versions(outdated: Outdated, server: u32) -> String {
    match outdated {
        Outdated::Client => format!(
            "ce programme est trop ancien pour le serveur (protocole {PROTOCOL_VERSION}, celui \
             du serveur est {server}) : mettre ce programme à jour."
        ),
        Outdated::Server => format!(
            "le serveur est trop ancien pour ce programme (protocole {server}, il faut au moins \
             {OLDEST_PROTOCOL_VERSION}) : demander à son admin de le mettre à jour."
        ),
    }
}

fn unknown_refusal() -> String {
    "refus du serveur, pour une raison que cette version du programme ne connaît pas : mettre \
     ce programme à jour."
        .to_owned()
}

/// The server refuses authentication.
fn connection_refused(code: &ErrorCode) -> String {
    match code {
        ErrorCode::WrongPassword | ErrorCode::PasswordRequired => {
            "mot de passe du serveur absent ou faux (variable DISVOICE_SERVER_PASSWORD).".to_owned()
        }
        ErrorCode::NicknameTaken => {
            "ce pseudo appartient déjà à une autre identité sur le serveur.".to_owned()
        }
        ErrorCode::Unknown => unknown_refusal(),
        ErrorCode::UnsupportedVersion { server_version } => {
            versions(Outdated::Client, *server_version)
        }
        ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::Forbidden
        | ErrorCode::NotFound
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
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
        | ErrorCode::TotalQuotaLocked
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
        | ErrorCode::Internal => format!("le serveur refuse la connexion ({code:?})."),
    }
}
