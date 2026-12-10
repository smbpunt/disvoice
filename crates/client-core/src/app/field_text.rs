//! Texte d'un champ tenu par le modèle. L'interface édite le champ et
//! envoie chaque changement ; le modèle ne réécrit le champ que dans des cas
//! précis (formulaire ouvert, message envoyé, modification commencée) et
//! numérote alors sa révision, pour que l'interface sache quand reprendre
//! son texte sans écraser une frappe en cours. Le champ retient aussi si
//! l'utilisateur l'a modifié : une popup modifiée ne se ferme pas au clic
//! extérieur (F68).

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

/// Saisie intacte, ou modifiée par l'utilisateur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Changes {
    /// Rien n'a été modifié.
    #[default]
    Untouched,
    /// L'utilisateur a modifié quelque chose.
    Modified,
}

impl Changes {
    /// Modifié si l'une des deux saisies l'est.
    pub(crate) fn or(self, other: Changes) -> Changes {
        match (self, other) {
            (Changes::Untouched, Changes::Untouched) => Changes::Untouched,
            (Changes::Modified, _) | (_, Changes::Modified) => Changes::Modified,
        }
    }

    /// Modifié si `modified` est vrai.
    pub(crate) fn when(modified: bool) -> Changes {
        if modified {
            Changes::Modified
        } else {
            Changes::Untouched
        }
    }
}

/// How the model last rewrote a field, which tells the field what to do
/// with its undo history (F225).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rewrite {
    /// The application replaced the text (field opened, message sent,
    /// form reset): the undo history starts afresh.
    #[default]
    Reset,
    /// The user changed the text through the application (toolbar button,
    /// completion, emoji inserted): one undo step.
    Edit,
}

/// Texte d'un champ, révision de sa dernière réécriture par le modèle, et
/// modification par l'utilisateur depuis.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FieldText {
    text: String,
    revision: u64,
    changes: Changes,
    rewrite: Rewrite,
}

impl FieldText {
    /// Champ écrit par le modèle.
    pub(crate) fn written(text: &str, revisions: &mut Revisions) -> Self {
        Self {
            text: text.to_owned(),
            revision: revisions.next(),
            changes: Changes::Untouched,
            rewrite: Rewrite::Reset,
        }
    }

    /// Le modèle réécrit le champ.
    pub(crate) fn write(&mut self, text: &str, revisions: &mut Revisions) {
        *self = Self::written(text, revisions);
    }

    /// The model rewrites the field on behalf of the user (toolbar button,
    /// completion): like [`Self::write`], but undoable in one step.
    pub(crate) fn write_edit(&mut self, text: &str, revisions: &mut Revisions) {
        self.write(text, revisions);
        self.rewrite = Rewrite::Edit;
    }

    /// L'utilisateur a modifié le champ : pas de nouvelle révision.
    pub(crate) fn edited(&mut self, text: String) {
        self.text = text;
        self.changes = Changes::Modified;
    }

    /// La saisie a été envoyée telle quelle : le champ la garde, mais elle
    /// ne compte plus comme une modification en cours.
    pub(crate) fn accept(&mut self) {
        self.changes = Changes::Untouched;
    }

    /// Modification par l'utilisateur depuis la dernière réécriture par le
    /// modèle.
    pub(crate) fn changes(&self) -> Changes {
        self.changes
    }

    /// Texte actuel.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Révision de la dernière réécriture par le modèle.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Kind of the last rewrite by the model.
    pub(crate) fn rewrite(&self) -> Rewrite {
        self.rewrite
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

    /// F225: a rewrite on behalf of the user is undoable; any other one
    /// starts the undo history afresh.
    #[test]
    fn rewrites_tell_whether_they_can_be_undone() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("a", &mut revisions);
        assert_eq!(field.rewrite(), Rewrite::Reset);
        field.write_edit("**a**", &mut revisions);
        assert_eq!((field.text(), field.rewrite()), ("**a**", Rewrite::Edit));
        field.edited("**a** b".to_owned());
        assert_eq!(field.rewrite(), Rewrite::Edit);
        field.write("", &mut revisions);
        assert_eq!(field.rewrite(), Rewrite::Reset);
    }

    /// F68 : une frappe marque le champ modifié ; une réécriture par le
    /// modèle ou une saisie envoyée le rend intact.
    #[test]
    fn user_edits_mark_the_field_modified() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("7443", &mut revisions);
        assert_eq!(field.changes(), Changes::Untouched);
        field.edited("744".to_owned());
        assert_eq!(field.changes(), Changes::Modified);
        field.accept();
        assert_eq!((field.text(), field.changes()), ("744", Changes::Untouched));
        field.edited(String::new());
        field.write("", &mut revisions);
        assert_eq!(field.changes(), Changes::Untouched);
        assert_eq!(Changes::Untouched.or(Changes::Modified), Changes::Modified);
        assert_eq!(
            Changes::Untouched.or(Changes::Untouched),
            Changes::Untouched
        );
        assert_eq!(Changes::when(false), Changes::Untouched);
    }
}
