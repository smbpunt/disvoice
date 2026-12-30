//! Administration, in French.

use disvoice_protocol::{
    ChannelAudience, FeatureState, FrameRate, HistoryMode, PlaybackPolicy, Role, ServerAccess,
    SharePolicy,
};

use crate::app::BanChoice;
use crate::i18n::FormattingLabel;
use crate::i18n::admin::{AdminAction, AdminLabel, AdminText};
use crate::i18n::launcher::definition;

pub(crate) fn label(label: AdminLabel) -> &'static str {
    match label {
        AdminLabel::Action(action) => action_label(action),
        AdminLabel::NotConnected => "Pas connecté au serveur",
        AdminLabel::NameRule => "Le nom fait de 1 à 64 caractères, sur une ligne",
        AdminLabel::ServerNameRule => "Le nom du serveur fait de 1 à 64 caractères",
        AdminLabel::PasswordRule => "Le mot de passe fait de 1 à 128 caractères, sur une ligne",
        AdminLabel::DurationTooLong => "Durée trop longue (10 ans au plus)",
        AdminLabel::DurationInvalid => "Durée invalide : un nombre suivi de m, h ou j (ex. 2h, 3j)",
        AdminLabel::Access(ServerAccess::Public) => "Serveur public",
        AdminLabel::Access(ServerAccess::PasswordProtected) => "Serveur protégé par mot de passe",
        AdminLabel::NoCategory => "Hors catégorie",
        AdminLabel::HistoryTitle => "Historique",
        AdminLabel::AudienceTitle => "Qui voit le canal",
        AdminLabel::FormattingTitle => "Mise en forme",
        AdminLabel::FilesTitle => "Qui envoie des fichiers",
        AdminLabel::BitrateTitle => "Débit",
        AdminLabel::CategoryTitle => "Catégorie",
        AdminLabel::MoveHint => "Glisser pour ranger, ou flèches ↑ ↓",
        AdminLabel::ShareRight => "Partage d'écran",
        AdminLabel::HistoryMode(HistoryMode::Full) => "Complet",
        AdminLabel::HistoryMode(HistoryMode::SinceJoin) => "Depuis l'arrivée",
        AdminLabel::ChannelAudience(ChannelAudience::Everyone) => "Pour tous",
        AdminLabel::ChannelAudience(ChannelAudience::Admins) => "Réservé aux admins",
        AdminLabel::WebcamRight => "Webcams",
        AdminLabel::SharePolicy(SharePolicy::Everyone) => "Tout le monde",
        AdminLabel::SharePolicy(SharePolicy::Admins) => "Admins seulement",
        AdminLabel::SharePolicy(SharePolicy::Nobody) => "Personne",
        AdminLabel::PlaybackTitle => "Musique et vidéos",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Everyone) => "Tout le monde",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Admins) => "Admins seulement",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Nobody) => "Personne",
        AdminLabel::PlaybackSwitch(FeatureState::Enabled) => "Activées",
        AdminLabel::PlaybackSwitch(FeatureState::Disabled) => "Coupées",
        AdminLabel::ShareLimits => "Partages d'écran",
        AdminLabel::WebcamLimits => "Webcams",
        AdminLabel::MaxDefinition => "Définition maximale",
        AdminLabel::MaxFrameRate => "Rythme maximal",
        AdminLabel::MaxBitrate => "Débit maximal",
        AdminLabel::WebcamsPerChannel => "Nombre par canal",
        AdminLabel::FrameRate(FrameRate::Fps30) => "30 images/s",
        AdminLabel::FrameRate(FrameRate::Fps60) => "60 images/s",
        AdminLabel::Definition(value) => definition(value),
        AdminLabel::GiveRole(Role::Member) => "Rétrograder",
        AdminLabel::GiveRole(Role::Admin) => "Promouvoir",
        AdminLabel::BanChoice(choice) => ban_choice(choice),
        AdminLabel::ChannelsTab => "Canaux",
        AdminLabel::MembersTab => "Membres",
        AdminLabel::ServerTab => "Serveur",
        AdminLabel::ServerName => "Nom du serveur",
        AdminLabel::RenameServer => "Renommer le serveur",
        AdminLabel::NewPassword => "Nouveau mot de passe",
        AdminLabel::MakePublic => "Rendre public",
        AdminLabel::SetPassword => "Définir le mot de passe",
        AdminLabel::TextKind => "Texte",
        AdminLabel::VoiceKind => "Vocal",
        AdminLabel::NewChannel => "Nom du canal",
        AdminLabel::NewCategory => "Nouvelle catégorie",
        AdminLabel::RenameHint => "Renommer",
        AdminLabel::DeleteChannelHint => "Supprimer le canal et tout son historique",
        AdminLabel::DeleteCategoryHint => "Supprimer la catégorie ; ses canaux restent",
        AdminLabel::ChannelSettings => "Réglages du canal",
        AdminLabel::CloseSettings => "Fermer les réglages",
        AdminLabel::NoChannelChosen => "Ouvrez les réglages d'un canal depuis la liste.",
        AdminLabel::TextChannel => "Canal texte",
        AdminLabel::VoiceChannel => "Canal vocal",
        AdminLabel::AccessGroup => "Accès",
        AdminLabel::MessagesGroup => "Messages",
        AdminLabel::KeepGroup => "Durées de garde",
        AdminLabel::VoiceGroup => "Vocal",
        AdminLabel::MediaGroup => "Partage et médias",
        AdminLabel::Online => "EN LIGNE",
        AdminLabel::KickButton => "Expulser",
        AdminLabel::StartBan => "Bannir…",
        AdminLabel::ConfirmBan => "Bannir",
        AdminLabel::DurationHint => "DURÉE (EX. 45M, 2H, 3J)",
        AdminLabel::BackToServer => "Retour au serveur",
        AdminLabel::Reconnecting => "Reconnexion…",
    }
}

fn action_label(action: AdminAction) -> &'static str {
    match action {
        AdminAction::Bitrate => "Débit du canal",
        AdminAction::History => "Historique du canal",
        AdminAction::Audience => "Accès au canal",
        AdminAction::Formatting => super::formatting::label(FormattingLabel::Request),
        AdminAction::SharePolicy => "Droit de partager l'écran",
        AdminAction::SetRole => "Changement de rôle",
        AdminAction::RemovePassword => "Suppression du mot de passe",
        AdminAction::CreateCategory => "Création de la catégorie",
        AdminAction::CreateChannel => "Création du canal",
        AdminAction::Rename => "Renommage",
        AdminAction::MoveCategory => "Déplacement de la catégorie",
        AdminAction::MoveChannel => "Déplacement du canal",
        AdminAction::DeleteCategory => "Suppression de la catégorie",
        AdminAction::DeleteChannel => "Suppression du canal",
        AdminAction::Kick => "Expulsion",
        AdminAction::Ban => "Bannissement",
        AdminAction::RenameServer => "Renommage du serveur",
        AdminAction::SetPassword => "Changement du mot de passe",
        AdminAction::ServerMute => "Coupure du micro",
        AdminAction::ServerUnmute => "Rétablissement du micro",
        AdminAction::MoveVoice => "Déplacement",
        AdminAction::RemoveFromVoice => "Sortie du vocal",
        AdminAction::WebcamPolicy => "Droit d'allumer sa webcam",
        AdminAction::PlaybackPolicy => "Droit de lancer musique et vidéos",
        AdminAction::PlaybackSwitch => "Musique et vidéos du serveur",
        AdminAction::PlaybackStatus => "État du programme de musique",
        AdminAction::VideoLimits => "Limites des vidéos",
        AdminAction::PriorityAttenuation => "Atténuation de la parole prioritaire",
    }
}

fn ban_choice(choice: BanChoice) -> &'static str {
    match choice {
        BanChoice::Hour => "1 heure",
        BanChoice::Day => "1 jour",
        BanChoice::Week => "7 jours",
        BanChoice::Month => "30 jours",
        BanChoice::Custom => "Autre durée",
        BanChoice::Permanent => "Définitif",
    }
}

pub(crate) fn text(text: &AdminText) -> String {
    match text {
        AdminText::Failed { action, reason } => format!("{} : {reason}", action_label(*action)),
        AdminText::ConfirmKick(name) => format!("Expulser {name} ? Il pourra revenir."),
        AdminText::Title(server) => format!("Administration — {server}"),
        AdminText::BanWho(name) => format!("Bannir {name} :"),
    }
}
