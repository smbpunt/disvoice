//! Traduction de l'interface (F186 à F189) : langue affichée, choix de
//! l'utilisateur et catalogues des textes, en français et en anglais.
//!
//! Chaque domaine a son type de message, dont les variantes portent leurs
//! paramètres typés, et chaque langue sa fonction par domaine, dans son
//! propre fichier (`fr/`, `en/`), avec un `match` exhaustif : une clé
//! absente d'une langue empêche la construction. On demande un texte par
//! `message.text(lang)`.
//!
//! Le bot, le MCP, `disvoice-cli`, les journaux et l'export de débogage ne
//! passent pas par ici, ou demandent toujours le français (F189).

#[cfg(feature = "share")]
mod admin;
#[cfg(feature = "share")]
mod admin_members;
#[cfg(feature = "share")]
mod agreement;
#[cfg(feature = "share")]
mod alerts;
#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "share")]
mod chat;
mod common;
#[cfg(feature = "share")]
mod connection;
#[cfg(feature = "share")]
mod cues;
#[cfg(feature = "share")]
mod desktop;
#[cfg(feature = "share")]
mod direct;
mod en;
#[cfg(feature = "share")]
mod errors;
#[cfg(feature = "share")]
mod format;
#[cfg(feature = "share")]
mod formatting;
mod fr;
#[cfg(feature = "share")]
mod friends;
#[cfg(feature = "share")]
mod gestures;
#[cfg(feature = "share")]
mod groups;
mod identity;
mod input;
#[cfg(feature = "share")]
mod notice;
#[cfg(feature = "share")]
mod notifications;
#[cfg(feature = "share")]
mod scope_settings;
#[cfg(feature = "share")]
mod see_as;
#[cfg(feature = "share")]
mod servers;
#[cfg(feature = "share")]
mod settings;
#[cfg(feature = "share")]
mod share;
mod translated;
#[cfg(feature = "share")]
mod video;
#[cfg(feature = "share")]
mod voice;
#[cfg(feature = "share")]
mod welcome;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

#[cfg(feature = "share")]
pub use admin::{AdminAction, AdminLabel, AdminText, tab_name};
#[cfg(feature = "share")]
pub use admin_members::{Ago, MemberGroup, MembersLabel, MembersText};
#[cfg(feature = "share")]
pub(crate) use agreement::{AgreementLabel, AgreementText, Shown};
#[cfg(feature = "share")]
pub use alerts::AlertText;
#[cfg(feature = "audio")]
pub use audio::AudioLabel;
#[cfg(feature = "share")]
pub use chat::ChatText;
pub use common::CommonLabel;
#[cfg(feature = "share")]
pub use connection::ConnectionText;
#[cfg(feature = "share")]
pub use cues::CueLabel;
#[cfg(feature = "share")]
pub use desktop::DesktopLabel;
#[cfg(feature = "share")]
pub use direct::{DirectLabel, DirectText};
#[cfg(feature = "share")]
pub(crate) use errors::ErrorText;
#[cfg(feature = "share")]
pub use format::FormatText;
#[cfg(feature = "share")]
pub(crate) use format::percent;
#[cfg(feature = "share")]
pub use formatting::FormattingLabel;
#[cfg(feature = "share")]
pub use friends::{FriendsLabel, FriendsText};
#[cfg(feature = "share")]
pub use gestures::GestureLabel;
#[cfg(feature = "share")]
pub use groups::{GroupLabel, GroupText};
pub use identity::{IdentityLabel, IdentityText};
pub use input::{InputLabel, InputText, NamedKey};
#[cfg(feature = "share")]
pub use notice::NoticeKind;
#[cfg(feature = "share")]
pub(crate) use notice::{Both, Notice, NoticeText};
#[cfg(feature = "share")]
pub use notifications::{NotifyLabel, NotifyText};
#[cfg(feature = "share")]
pub(crate) use scope_settings::{Above, ScopeLabel, ScopeText};
#[cfg(feature = "share")]
pub(crate) use see_as::{SeeAsLabel, SeeAsPlace, SeeAsReason, SeeAsText};
#[cfg(feature = "share")]
pub use servers::{DialogLabel, HomeLabel, ServersLabel, ServersText};
#[cfg(feature = "share")]
pub use settings::{SavedFile, SettingsLabel, SettingsPageLabel, SettingsText};
#[cfg(feature = "share")]
pub use share::{ShareLabel, ShareText, ViewerLabel};
pub use translated::Translated;
#[cfg(feature = "share")]
pub use video::{WebcamLabel, WebcamText};
#[cfg(feature = "share")]
pub use voice::{VoiceLabel, VoiceText};
#[cfg(feature = "share")]
pub use welcome::WelcomeLabel;
#[cfg(feature = "share")]
pub(crate) use welcome::WelcomeText;
#[cfg(feature = "share")]
mod actions;
#[cfg(feature = "share")]
pub use actions::ActionLabel;
#[cfg(feature = "share")]
mod reactions;
#[cfg(feature = "share")]
pub use reactions::ReactionText;
#[cfg(feature = "share")]
mod launcher;
#[cfg(feature = "share")]
pub use launcher::LauncherLabel;
#[cfg(feature = "share")]
mod library;
#[cfg(feature = "share")]
pub use library::{LibraryLabel, LibraryText};
#[cfg(feature = "share")]
mod link_previews;
#[cfg(feature = "share")]
pub use link_previews::{LinkPreviewLabel, LinkPreviewText};
#[cfg(feature = "share")]
mod member_card;
#[cfg(feature = "share")]
pub use member_card::{CardRemoval, MemberCardLabel, MemberCardText};
#[cfg(feature = "share")]
mod playback;
mod watch;
#[cfg(feature = "share")]
pub use playback::{NotPlayed, PlaybackLabel, PlaybackText};
#[cfg(feature = "share")]
pub(crate) use playback::{command_word, media_words};
pub use watch::WatchLabel;
#[cfg(feature = "share")]
mod music_program;
#[cfg(feature = "share")]
pub use music_program::MusicProgramText;
#[cfg(feature = "share")]
mod pins;
#[cfg(feature = "share")]
pub use pins::{PinsLabel, PinsText};
#[cfg(feature = "share")]
mod palette;
#[cfg(feature = "share")]
mod presence;
#[cfg(feature = "share")]
pub use presence::PresenceLabel;
#[cfg(feature = "share")]
mod profile;
#[cfg(feature = "share")]
pub use profile::{ProfileLabel, ProfileText};
#[cfg(feature = "share")]
mod replies;
#[cfg(feature = "share")]
pub use replies::{ReplyLabel, ReplyText};
#[cfg(feature = "share")]
mod roles;
#[cfg(feature = "share")]
pub use roles::{RolesLabel, RolesText};
#[cfg(feature = "share")]
mod search;
#[cfg(feature = "share")]
pub use search::{SearchLabel, SearchText};
#[cfg(feature = "share")]
mod server_photo;
#[cfg(feature = "share")]
pub use server_photo::{ServerPhotoLabel, ServerPhotoText};
#[cfg(feature = "share")]
mod server_theme;
#[cfg(feature = "share")]
pub use server_theme::ServerThemeLabel;
#[cfg(feature = "share")]
pub(crate) use server_theme::ServerThemeText;
#[cfg(feature = "share")]
mod themes;
#[cfg(feature = "share")]
pub use themes::ThemeLabel;
#[cfg(feature = "share")]
pub(crate) use themes::ThemeText;
#[cfg(feature = "files")]
mod files;
#[cfg(feature = "files")]
pub use files::{
    FilesLabel, FilesText, PictureLabel, TransferLabel, TransferText, TransferWhy, downloaded,
    position as picture_position, progress as file_progress, size as file_size,
};
#[cfg(feature = "files")]
mod versions;
#[cfg(feature = "files")]
pub use versions::VersionText;
#[cfg(feature = "share")]
mod gifs;
#[cfg(feature = "share")]
pub use gifs::{GifLabel, GifText, ImportUnprepared};
#[cfg(feature = "share")]
mod storage;
#[cfg(feature = "share")]
pub(crate) use storage::typed_size;
#[cfg(feature = "share")]
pub use storage::{Removed, StorageAction, StorageLabel, StorageText, amount as cleanup_amount};

/// Langue de l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Français.
    Fr,
    /// Anglais.
    En,
}

impl Lang {
    /// Langue de l'interface pour la langue du système, donnée comme la
    /// rend le système (BCP 47 : `fr-FR` ; POSIX : `fr_CA.UTF-8`) : le
    /// français pour toute variante du français, l'anglais pour tout le
    /// reste, chaîne vide comprise (F186).
    pub fn from_locale(locale: &str) -> Self {
        let primary = locale
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or_default()
            .trim();
        if primary.eq_ignore_ascii_case("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }
}

/// Langue choisie dans les réglages (F186), gardée dans `interface.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageChoice {
    /// Celle du système (par défaut).
    #[default]
    System,
    /// Français.
    Fr,
    /// Anglais.
    En,
}

impl LanguageChoice {
    /// Tous les choix, dans l'ordre d'affichage.
    pub const ALL: [Self; 3] = [Self::System, Self::Fr, Self::En];

    /// Langue affichée pour ce choix, `system` étant la langue du système
    /// déjà résolue par [`Lang::from_locale`].
    pub fn resolve(self, system: Lang) -> Lang {
        match self {
            Self::System => system,
            Self::Fr => Lang::Fr,
            Self::En => Lang::En,
        }
    }
}
