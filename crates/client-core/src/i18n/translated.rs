//! Message gardé avant d'être affiché (bandeau d'information) : rendu
//! dans chaque langue au moment de l'événement, tant que son erreur est à
//! portée, puis choisi dans la langue affichée à chaque écran (F186,
//! F188). Un changement de langue s'applique donc aussi au message déjà
//! affiché.

use super::Lang;

/// Texte d'un message dans chaque langue de l'interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    fr: String,
    en: String,
}

impl Translated {
    /// Rend le message dans chaque langue avec `render`, qui reçoit la
    /// langue à écrire.
    pub fn new(render: impl Fn(Lang) -> String) -> Self {
        Self {
            fr: render(Lang::Fr),
            en: render(Lang::En),
        }
    }

    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr => &self.fr,
            Lang::En => &self.en,
        }
    }
}

/// En test : le même texte dans chaque langue.
#[cfg(test)]
impl From<&str> for Translated {
    fn from(text: &str) -> Self {
        Self::new(|_| text.to_owned())
    }
}
