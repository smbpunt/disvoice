//! Texte d'un champ tenu par le modèle. L'interface édite le champ et
//! envoie chaque changement ; le modèle ne réécrit le champ que dans des cas
//! précis (formulaire ouvert, message envoyé, modification commencée) et
//! numérote alors sa révision, pour que l'interface sache quand reprendre
//! son texte sans écraser une frappe en cours.

/// Compteur des réécritures de champs par le modèle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Revisions(u64);

impl Revisions {
    /// Révision suivante.
    pub(crate) fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// Texte d'un champ et révision de sa dernière réécriture par le modèle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FieldText {
    text: String,
    revision: u64,
}

impl FieldText {
    /// Champ écrit par le modèle.
    pub(crate) fn written(text: &str, revisions: &mut Revisions) -> Self {
        Self {
            text: text.to_owned(),
            revision: revisions.next(),
        }
    }

    /// Le modèle réécrit le champ.
    pub(crate) fn write(&mut self, text: &str, revisions: &mut Revisions) {
        *self = Self::written(text, revisions);
    }

    /// L'utilisateur a modifié le champ : pas de nouvelle révision.
    pub(crate) fn edited(&mut self, text: String) {
        self.text = text;
    }

    /// Texte actuel.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Révision de la dernière réécriture par le modèle.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_model_writes_bump_the_revision() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("a", &mut revisions);
        let first = field.revision();
        field.edited("ab".to_owned());
        assert_eq!((field.text(), field.revision()), ("ab", first));
        field.write("", &mut revisions);
        assert!(field.revision() > first);
    }
}
