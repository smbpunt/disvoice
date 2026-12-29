//! Page de réglages : onglets, audio et micro, raccourcis, apparence,
//! identité, à propos et journaux (F61 à F64, F100 à F103, F127, F142 à
//! F149, F161, F186), et jeton admin (F42).

use super::{Lang, LanguageChoice, en, fr};
use crate::app::{Disclosure, LogLevelFilter, SettingsTab, ThemeChoice};
use crate::input::InputError;

/// Libellé court de la page de réglages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsLabel {
    /// Onglet.
    Tab(SettingsTab),
    /// Filtre des journaux.
    LogFilter(LogLevelFilter),
    /// Lien qui ouvre ou replie les réglages audio avancés (F146).
    AdvancedToggle(Disclosure),
    /// Titre du choix du thème (F161).
    ThemeTitle,
    /// Theme offered; the imported ones have their own name, unless their
    /// file is too damaged to tell.
    Theme(ThemeChoice),
    /// Titre du choix de la langue (F186).
    LanguageTitle,
    /// Choix de la langue.
    Language(LanguageChoice),
    /// Curseur du seuil d'activation vocale (F20).
    ThresholdSlider,
    /// Curseur du gain du micro (F23).
    GainSlider,
    /// Curseur du volume des sons d'interface (F60).
    CueVolumeSlider,
    /// Curseur du volume d'un utilisateur, dans sa fiche (F24).
    UserVolumeSlider,
    /// "Advanced" stopped: the machine did not keep up (F126).
    AdvancedTooSlow,
    /// "Advanced" could not start, or broke down (F126).
    AdvancedFailed,
    /// Push-to-talk sans touche (F100).
    ChooseKey,
    /// Lien vers l'onglet « Raccourcis » (F142).
    ChangeKey,
    /// Bouton du test du micro, au repos (F127).
    MicTestStart,
    /// Explication du test du micro, au repos.
    MicTestIdleHint,
    /// Bouton du test du micro, pendant l'enregistrement.
    MicTestStop,
    /// Explication pendant l'enregistrement.
    MicTestRecordingHint,
    /// Bouton du test du micro, pendant la relecture.
    MicTestStopPlayback,
    /// Explication pendant la relecture.
    MicTestPlayingHint,
    /// Périphérique audio par défaut du système (F22).
    SystemDefaultDevice,
    /// Consigne pendant la saisie d'une touche (F100, F143).
    CaptureHint,
    /// Touche ou raccourci absent ou effacé.
    NoKey,
    /// Bouton de saisie, pendant la saisie.
    Pressing,
    /// Bouton de saisie, au repos.
    Modify,
    /// Combinaison refusée pour le push-to-talk (F100).
    CombinationRefused,
    /// Touche refusée pour le push-to-talk.
    KeyRefused,
    /// Bouton d'export des journaux (F148).
    ExportLogs,
    /// Jeton admin mal formé (F42).
    TokenFormat,
    /// Jeton admin refusé par le serveur.
    TokenRefused,
    /// Chemin du fichier d'identité absent (F03).
    PathMissing,
    /// Chemin du fichier d'identité relatif.
    PathNotAbsolute,
    /// Import de l'identité réussi.
    IdentityImported,
}

impl SettingsLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::settings::label(self),
            Lang::En => en::settings::label(self),
        }
    }
}

/// Libellé de la page de réglages hors des onglets : colonne des
/// onglets, fiche d'un utilisateur, journaux (F61, F64, F147).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPageLabel {
    /// Titre de la colonne des onglets, en capitales.
    Title,
    /// Bouton qui ferme la page de réglages.
    CloseWithEscape,
    /// Bouton qui ouvre les réglages du système (F103).
    OpenSystemSettings,
    /// Bouton qui efface un raccourci (F143).
    ClearShortcut,
    /// Titre de la vue des journaux (F64).
    LogsTitle,
    /// Explication de la vue des journaux.
    LogsHint,
    /// Bouton qui copie les journaux.
    CopyLogs,
    /// Bouton qui ouvre le fichier des journaux.
    OpenLogFile,
    /// Aucune ligne de journal à montrer.
    NoLogLine,
    /// Bouton qui ouvre le dossier des données (F147).
    OpenDataDir,
}

impl SettingsPageLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::settings::page(self),
            Lang::En => en::settings::page(self),
        }
    }
}

/// Fichier du client qui n'a pas pu être écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedFile {
    /// Liste des serveurs (F05).
    Servers,
    /// Réglages audio.
    Audio,
    /// Réglages d'interface (F161, F186).
    Interface,
    /// Rangement de « Vos serveurs » (F179).
    Library,
    /// Notification settings and levels (F342, F349).
    Notifications,
}

/// Phrase de la page de réglages, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsText {
    /// Périphérique enregistré mais absent (F22).
    AbsentDevice(String),
    /// Avertissement avant d'importer ce fichier d'identité (F03).
    ConfirmImport(String),
    /// Écoute des touches refusée (F103).
    InputProblem(InputError),
    /// Identité exportée vers ce chemin.
    IdentityExported(String),
    /// Export (identité ou journaux) impossible, avec la raison.
    ExportFailed(String),
    /// Import de l'identité impossible, avec la raison.
    ImportFailed(String),
    /// Échec du jeton admin hors de sa fenêtre.
    TokenFailed(String),
    /// Réglages audio illisibles, remplacés par ceux par défaut.
    PrefsReset(String),
    /// Fichier du client non enregistré.
    SaveFailed(SavedFile, String),
    /// Fichier des journaux illisible (F64).
    LogsUnreadable(String),
    /// Lecture des journaux interrompue.
    LogsInterrupted(String),
    /// Touche du push-to-talk, en toutes lettres (F100).
    PushToTalkKey(String),
}

impl SettingsText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::settings::text(self),
            Lang::En => en::settings::text(self),
        }
    }
}
