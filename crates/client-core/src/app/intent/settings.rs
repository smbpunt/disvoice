//! Onglets de la page de réglages et filtre des journaux.

use crate::i18n::{Lang, SettingsLabel};

/// Onglet de la page de réglages (F61, F142, F147, F161, F186).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// Audio et micro (F62, F146).
    Audio,
    /// Push-to-talk et raccourcis du micro et du casque (F142).
    Shortcuts,
    /// Thème et langue (F161, F186).
    Appearance,
    /// Export et import de l'identité (F63).
    Identity,
    /// Version, licence, système, dossier des données et export des
    /// journaux (F147, F148) ; journaux cachés (F149).
    About,
}

impl SettingsTab {
    /// Tous les onglets, dans l'ordre d'affichage : « Apparence » entre
    /// « Raccourcis » et « Identité », « À propos » en dernier (F61).
    pub const ALL: [SettingsTab; 5] = [
        SettingsTab::Audio,
        SettingsTab::Shortcuts,
        SettingsTab::Appearance,
        SettingsTab::Identity,
        SettingsTab::About,
    ];

    /// Libellé de l'onglet en français ; l'interface prend [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Libellé de l'onglet dans la langue de l'interface.
    pub fn text(self, lang: Lang) -> &'static str {
        SettingsLabel::Tab(self).text(lang)
    }
}

/// Filtre de niveau des journaux (F64) : niveau minimal affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LogLevelFilter {
    /// Toutes les lignes, détails de mise au point compris.
    #[default]
    All,
    /// Informations, avertissements et erreurs.
    Info,
    /// Avertissements et erreurs.
    Warn,
    /// Erreurs seules.
    Error,
}

impl LogLevelFilter {
    /// Tous les filtres, dans l'ordre d'affichage.
    pub const ALL: [LogLevelFilter; 4] = [
        LogLevelFilter::All,
        LogLevelFilter::Info,
        LogLevelFilter::Warn,
        LogLevelFilter::Error,
    ];

    /// Libellé du filtre en français ; l'interface prend [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Libellé du filtre dans la langue de l'interface.
    pub fn text(self, lang: Lang) -> &'static str {
        SettingsLabel::LogFilter(self).text(lang)
    }
}
