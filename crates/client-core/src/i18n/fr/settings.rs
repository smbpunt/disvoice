//! Page de réglages, en français.

use crate::app::{Disclosure, LogLevelFilter, SettingsTab, ThemeChoice};
use crate::i18n::LanguageChoice;
use crate::i18n::ThemeLabel;
use crate::i18n::settings::{SavedFile, SettingsLabel, SettingsPageLabel, SettingsText};
use crate::input::InputError;

pub(crate) fn label(label: SettingsLabel) -> &'static str {
    match label {
        SettingsLabel::Tab(choice) => tab(choice),
        SettingsLabel::LogFilter(choice) => log_filter(choice),
        SettingsLabel::AdvancedToggle(Disclosure::Collapsed) => "Afficher les réglages avancés",
        SettingsLabel::AdvancedToggle(Disclosure::Expanded) => "Masquer les réglages avancés",
        SettingsLabel::ThemeTitle => "Thème",
        SettingsLabel::Theme(choice) => theme(choice),
        SettingsLabel::LanguageTitle => "Langue",
        SettingsLabel::Language(choice) => language(choice),
        SettingsLabel::ThresholdSlider => "Seuil d'activation vocale",
        SettingsLabel::GainSlider => "Gain du micro",
        SettingsLabel::CueVolumeSlider => "Volume des sons",
        SettingsLabel::UserVolumeSlider => "Volume",
        SettingsLabel::AdvancedTooSlow => {
            "Avancée s'est arrêtée : votre ordinateur n'arrivait plus à suivre. \
             Standard est utilisé. Fermez des applications, puis cliquez sur Avancée \
             pour réessayer."
        }
        SettingsLabel::AdvancedFailed => {
            "Avancée ne fonctionne pas sur cet ordinateur pour le moment. \
             Standard est utilisé. Cliquez sur Avancée pour réessayer."
        }
        SettingsLabel::ChooseKey => "Choisissez une touche : sans elle, le micro reste fermé.",
        SettingsLabel::ChangeKey => "Changer la touche",
        SettingsLabel::MicTestStart => "Tester mon micro",
        SettingsLabel::MicTestIdleHint => {
            "Enregistre jusqu'à 20 secondes, puis rejoue avec le traitement choisi. \
             Rien n'est envoyé."
        }
        SettingsLabel::MicTestStop => "Arrêter et réécouter",
        SettingsLabel::MicTestRecordingHint => "Enregistrement : parlez (20 secondes au plus).",
        SettingsLabel::MicTestStopPlayback => "Arrêter la relecture",
        SettingsLabel::MicTestPlayingHint => "Relecture avec le traitement choisi.",
        SettingsLabel::SystemDefaultDevice => "Par défaut du système",
        SettingsLabel::CaptureHint => {
            "Appuyez sur une touche ou un bouton de souris (Échap : annuler)."
        }
        SettingsLabel::NoKey => "Aucune",
        SettingsLabel::Pressing => "Appuyez…",
        SettingsLabel::Modify => "Modifier",
        SettingsLabel::CombinationRefused => "Une seule touche, sans Ctrl, Maj, Alt ni Cmd.",
        SettingsLabel::KeyRefused => "Cette touche ne peut pas servir de push-to-talk.",
        SettingsLabel::ExportLogs => "Exporter les journaux",
        SettingsLabel::TokenFormat => "Le jeton fait 32 caractères hexadécimaux",
        SettingsLabel::TokenRefused => "Jeton invalide ou déjà utilisé",
        SettingsLabel::PathMissing => "Indiquez le chemin du fichier",
        SettingsLabel::PathNotAbsolute => {
            "Indiquez un chemin complet (ex. /Users/moi/identite.json)"
        }
        SettingsLabel::IdentityImported => "Identité importée : reconnexion aux serveurs",
    }
}

pub(crate) fn page(label: SettingsPageLabel) -> &'static str {
    match label {
        SettingsPageLabel::Title => "RÉGLAGES",
        SettingsPageLabel::CloseWithEscape => "Fermer (Échap)",
        SettingsPageLabel::OpenSystemSettings => "Ouvrir les réglages du système",
        SettingsPageLabel::ClearShortcut => "Effacer",
        SettingsPageLabel::LogsTitle => "Journaux",
        SettingsPageLabel::LogsHint => {
            "Dernières lignes du fichier des journaux, mises à jour tant que cet onglet est \
             ouvert."
        }
        SettingsPageLabel::CopyLogs => "Copier",
        SettingsPageLabel::OpenLogFile => "Ouvrir le fichier",
        SettingsPageLabel::NoLogLine => "Aucune ligne pour l'instant.",
        SettingsPageLabel::OpenDataDir => "Ouvrir le dossier",
    }
}

fn tab(choice: SettingsTab) -> &'static str {
    match choice {
        SettingsTab::Audio => "Audio et micro",
        SettingsTab::Shortcuts => "Raccourcis",
        SettingsTab::Notifications => "Notifications",
        SettingsTab::Appearance => "Apparence",
        SettingsTab::Profile => "Profil",
        SettingsTab::About => "À propos",
    }
}

fn log_filter(choice: LogLevelFilter) -> &'static str {
    match choice {
        LogLevelFilter::All => "Tout",
        LogLevelFilter::Info => "Infos",
        LogLevelFilter::Warn => "Avertissements",
        LogLevelFilter::Error => "Erreurs",
    }
}

fn theme(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "Système",
        ThemeChoice::Light => "Clair",
        ThemeChoice::Dark => "Sombre",
        ThemeChoice::Neon => "Néon",
        ThemeChoice::BlackAndRed => "Noir et rouge",
        ThemeChoice::LightLines => "Lignes de lumière",
        ThemeChoice::Imported(_) => super::themes::label(ThemeLabel::Unnamed),
    }
}

fn language(choice: LanguageChoice) -> &'static str {
    match choice {
        LanguageChoice::System => "Système",
        LanguageChoice::Fr => "Français",
        LanguageChoice::En => "English",
    }
}

pub(crate) fn text(text: &SettingsText) -> String {
    match text {
        SettingsText::AbsentDevice(id) => format!("{id} (absent)"),
        SettingsText::ConfirmImport(path) => format!(
            "Importer {path} remplacera votre identité actuelle. Sans export préalable, elle \
             sera perdue, avec vos rôles sur chaque serveur. Les connexions seront refaites."
        ),
        SettingsText::InputProblem(error) => input_problem(error),
        SettingsText::IdentityExported(path) => format!("Identité exportée vers {path}"),
        SettingsText::ExportFailed(error) => format!("Export impossible : {error}"),
        SettingsText::ImportFailed(error) => format!("Import impossible : {error}"),
        SettingsText::TokenFailed(reason) => format!("Jeton admin : {reason}"),
        SettingsText::PrefsReset(error) => format!("{error} : réglages par défaut"),
        SettingsText::SaveFailed(file, error) => format!("{} : {error}", saved_file(*file)),
        SettingsText::LogsUnreadable(error) => format!("Fichier des journaux illisible : {error}"),
        SettingsText::LogsInterrupted(error) => {
            format!("Lecture des journaux interrompue : {error}")
        }
        SettingsText::PushToTalkKey(key) => format!("Touche : {key}"),
    }
}

fn saved_file(file: SavedFile) -> &'static str {
    match file {
        SavedFile::Servers => "Liste des serveurs non enregistrée",
        SavedFile::Audio => "Réglages audio non enregistrés",
        SavedFile::Interface => "Réglages d'interface non enregistrés",
        SavedFile::Library => "Rangement des serveurs non enregistré",
        SavedFile::Notifications => "Réglages des notifications non enregistrés",
    }
}

/// Phrase unique qui explique un refus de l'écoute de la touche (F103).
fn input_problem(error: &InputError) -> String {
    let cause = match error {
        InputError::Unavailable => "pas d'écoute des touches sur ce système",
        InputError::PermissionDenied => {
            // F103 : ce qu'il faut faire, puis réessayer par une saisie.
            return "Push-to-talk indisponible : le système n'autorise pas Disvoice à lire les \
                    touches. Autorisez-le dans les réglages du système (Confidentialité et \
                    sécurité, Surveillance des saisies), puis choisissez de nouveau la touche. \
                    L'activation vocale reste utilisable."
                .to_owned();
        }
        InputError::InvalidKey => "touche invalide, choisissez-en une autre",
    };
    format!("Push-to-talk indisponible ({cause}). L'activation vocale reste utilisable.")
}
