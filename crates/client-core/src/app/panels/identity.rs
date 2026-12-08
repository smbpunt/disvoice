//! Export et import de l'identité (F03) : chemin du fichier, avertissement
//! avant de remplacer l'identité actuelle, résultat lisible.

use std::path::PathBuf;

use super::super::field_text::{FieldText, Revisions};
use super::parse_path;
use crate::i18n::{SettingsLabel, Translated};

/// Où en est le panneau d'identité.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IdentityStage {
    /// Saisie du chemin.
    Editing,
    /// Import demandé : l'utilisateur doit confirmer qu'il remplace son
    /// identité actuelle.
    ConfirmImport(PathBuf),
    /// Export ou import en cours.
    Busy,
}

/// Résultat de la dernière opération.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    Done(Translated),
    Failed(Reason),
}

/// Raison d'un échec : un chemin à corriger, ou l'échec de l'export ou de
/// l'import ; l'un et l'autre sont écrits dans la langue affichée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    Path(SettingsLabel),
    Said(Translated),
}

/// Panneau d'identité.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IdentityPanel {
    pub(crate) path: FieldText,
    pub(crate) stage: IdentityStage,
    pub(crate) outcome: Option<Outcome>,
}

/// Ce que demande le panneau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IdentityRequest {
    Export(PathBuf),
    Import(PathBuf),
}

impl IdentityPanel {
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            path: FieldText::written("", revisions),
            stage: IdentityStage::Editing,
            outcome: None,
        }
    }

    /// Chemin choisi dans le sélecteur natif.
    pub(crate) fn chosen(&mut self, path: &std::path::Path, revisions: &mut Revisions) {
        if self.stage == IdentityStage::Editing {
            self.path.write(&path.to_string_lossy(), revisions);
            self.outcome = None;
        }
    }

    /// Export vers le chemin saisi.
    pub(crate) fn export(&mut self) -> Option<IdentityRequest> {
        let path = self.valid_path()?;
        self.stage = IdentityStage::Busy;
        Some(IdentityRequest::Export(path))
    }

    /// Import : d'abord l'avertissement, rien n'est remplacé.
    pub(crate) fn ask_import(&mut self) {
        if let Some(path) = self.valid_path() {
            self.stage = IdentityStage::ConfirmImport(path);
        }
    }

    /// Import confirmé.
    pub(crate) fn confirm_import(&mut self) -> Option<IdentityRequest> {
        let IdentityStage::ConfirmImport(path) = &self.stage else {
            return None;
        };
        let path = path.clone();
        self.stage = IdentityStage::Busy;
        Some(IdentityRequest::Import(path))
    }

    /// Échap : renonce à l'import confirmé ; `false` s'il n'y avait rien à
    /// annuler (le panneau se ferme alors).
    pub(crate) fn cancel(&mut self) -> bool {
        match self.stage {
            IdentityStage::ConfirmImport(_) => {
                self.stage = IdentityStage::Editing;
                true
            }
            IdentityStage::Editing | IdentityStage::Busy => false,
        }
    }

    /// Fin de l'opération.
    pub(crate) fn finished(&mut self, outcome: Outcome) {
        self.stage = IdentityStage::Editing;
        self.outcome = Some(outcome);
    }

    fn valid_path(&mut self) -> Option<PathBuf> {
        if self.stage != IdentityStage::Editing {
            return None;
        }
        match parse_path(self.path.text()) {
            Ok(path) => {
                self.outcome = None;
                Some(path)
            }
            Err(error) => {
                self.outcome = Some(Outcome::Failed(Reason::Path(error)));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F03 : l'import demande confirmation avant de remplacer l'identité.
    #[test]
    fn import_warns_before_replacing() {
        let mut revisions = Revisions::default();
        let mut panel = IdentityPanel::new(&mut revisions);
        panel.ask_import();
        assert!(matches!(panel.outcome, Some(Outcome::Failed(_))));
        panel.path.edited("relatif.json".to_owned());
        panel.ask_import();
        assert_eq!(panel.stage, IdentityStage::Editing);
        panel.chosen(std::path::Path::new("/tmp/id.json"), &mut revisions);
        panel.ask_import();
        assert!(matches!(panel.stage, IdentityStage::ConfirmImport(_)));
        assert!(panel.cancel());
        assert_eq!(panel.stage, IdentityStage::Editing);
        panel.ask_import();
        assert_eq!(
            panel.confirm_import(),
            Some(IdentityRequest::Import("/tmp/id.json".into()))
        );
        assert_eq!(panel.confirm_import(), None);
    }

    #[test]
    fn export_needs_a_full_path() {
        let mut revisions = Revisions::default();
        let mut panel = IdentityPanel::new(&mut revisions);
        panel.path.edited(" /tmp/sauvegarde.json ".to_owned());
        assert_eq!(
            panel.export(),
            Some(IdentityRequest::Export("/tmp/sauvegarde.json".into()))
        );
        assert_eq!(panel.stage, IdentityStage::Busy);
        panel.finished(Outcome::Done("ok".into()));
        assert_eq!(panel.stage, IdentityStage::Editing);
    }
}
