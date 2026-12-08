//! Identité (F03), dans l'onglet de la page de réglages (F63) : export,
//! import après avertissement ; jeton admin du
//! premier démarrage (F42), ouvert aux membres puisqu'il sert à devenir
//! admin.

use std::path::Path;

use disvoice_protocol::{AdminToken, ClientMessage, ErrorCode, Role};

use super::super::audio_prefs::{AudioPrefs, AudioPrefsError};
use super::super::command::{Command, Purpose};
use super::super::field_text::FieldText;
use super::super::panels::identity::{IdentityPanel, IdentityRequest, Outcome, Reason};
use super::super::panels::{Panel, TokenPanel};
use super::super::states::ServerStates;
use super::{AppModel, Screen, Slot};
use crate::i18n::{ConnectionText, ErrorText, Lang, SettingsLabel, SettingsText, Translated};
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// Fichiers lus au lancement : réglages audio (ou l'erreur qui les a
    /// fait remplacer par ceux par défaut) et clé publique.
    pub(crate) fn loaded(
        &mut self,
        prefs: AudioPrefs,
        prefs_error: Option<AudioPrefsError>,
        public_key: String,
    ) {
        self.prefs = prefs;
        self.public_key = public_key;
        self.notice = prefs_error.map(|error| {
            Translated::new(|lang| {
                SettingsText::PrefsReset(ErrorText::AudioPrefs(&error).text(lang)).text(lang)
            })
        });
    }

    pub(super) fn path_chosen(&mut self, path: &Path) -> Vec<Command> {
        if let Some(panel) = identity_page(self.panel.as_mut()) {
            panel.chosen(path, &mut self.revisions);
        }
        Vec::new()
    }

    pub(super) fn export_identity(&mut self) -> Vec<Command> {
        self.identity_request(IdentityPanel::export)
    }

    /// Demande l'import : l'avertissement s'affiche d'abord.
    pub(super) fn import_identity(&mut self) -> Vec<Command> {
        if let Some(panel) = identity_page(self.panel.as_mut()) {
            panel.ask_import();
        }
        Vec::new()
    }

    pub(super) fn confirm_import(&mut self) -> Vec<Command> {
        self.identity_request(IdentityPanel::confirm_import)
    }

    fn identity_request(
        &mut self,
        request: impl FnOnce(&mut IdentityPanel) -> Option<IdentityRequest>,
    ) -> Vec<Command> {
        let Some(panel) = identity_page(self.panel.as_mut()) else {
            return Vec::new();
        };
        match request(panel) {
            Some(IdentityRequest::Export(path)) => vec![Command::ExportIdentity(path)],
            Some(IdentityRequest::Import(path)) => vec![Command::ImportIdentity(path)],
            None => Vec::new(),
        }
    }

    /// Fin d'un export ou d'un import ; onglet quitté entre-temps, un échec
    /// passe au bandeau d'information.
    pub(crate) fn identity_finished(&mut self, outcome: Result<Translated, Translated>) {
        let outcome = match outcome {
            Ok(done) => Outcome::Done(done),
            Err(error) => Outcome::Failed(Reason::Said(error)),
        };
        match identity_page(self.panel.as_mut()) {
            Some(panel) => panel.finished(outcome),
            None => {
                if let Outcome::Failed(Reason::Said(error)) = outcome {
                    self.notice = Some(error);
                }
            }
        }
    }

    /// Nouvelle identité : toutes les connexions sont refaites, l'écran
    /// repart de la liste des serveurs enregistrés.
    pub(crate) fn identity_switched(&mut self, public_key: String) -> Vec<Command> {
        self.public_key = public_key;
        self.slots.clear();
        self.screen = Screen::Home;
        self.form = None;
        self.modals = Default::default();
        self.drafts.clear();
        self.voice_links.clear();
        self.composer.park(&mut self.revisions);
        self.start()
    }

    /// Saisie du jeton admin sur le serveur affiché, connecté.
    pub(super) fn open_token(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(Slot::is_online);
        if online && states.state(server).is_some() {
            self.panel = Some(Panel::Token(TokenPanel {
                server,
                token: FieldText::written("", &mut self.revisions),
                error: None,
                sent: false,
            }));
        }
        Vec::new()
    }

    pub(super) fn redeem_token(&mut self) -> Vec<Command> {
        let Some(Panel::Token(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        match AdminToken::from_hex(panel.token.text().trim()) {
            Ok(token) => {
                panel.error = None;
                panel.sent = true;
                // Devenir admin par son propre jeton n'est pas « nommé
                // admin » (F134).
                self.alerts.redeeming = Some(panel.server);
                vec![Command::Request {
                    server: panel.server,
                    message: ClientMessage::RedeemAdminToken { token },
                    purpose: Purpose::Token,
                }]
            }
            Err(_) => {
                panel.error = Some(Translated::new(|lang| {
                    SettingsLabel::TokenFormat.text(lang).to_owned()
                }));
                Vec::new()
            }
        }
    }

    /// Refus du jeton.
    pub(super) fn token_failed(&mut self, error: &RequestError) {
        self.alerts.redeeming = None;
        let zone = self.zone;
        let reason = |lang: Lang| match error {
            RequestError::Rejected(ErrorCode::InvalidAdminToken) => {
                SettingsLabel::TokenRefused.text(lang).to_owned()
            }
            other => ConnectionText::Request(other.clone(), zone).text(lang),
        };
        match self.panel.as_mut() {
            Some(Panel::Token(panel)) => {
                panel.error = Some(Translated::new(reason));
                panel.sent = false;
            }
            Some(_) | None => {
                let text =
                    Translated::new(|lang| SettingsText::TokenFailed(reason(lang)).text(lang));
                self.notice = Some(text);
            }
        }
    }

    /// Notre rôle a changé sur un serveur : le jeton accepté ferme sa
    /// saisie, un admin rétrogradé perd le menu d'administration (le
    /// bandeau vient de `alerts`, F134).
    pub(super) fn own_role_changed(&mut self, server: ServerId, role: Role) {
        let close = match (&self.panel, role) {
            (Some(Panel::Token(panel)), Role::Admin) => panel.server == server,
            (Some(Panel::Admin(panel)), Role::Member) => panel.server == server,
            (Some(_) | None, Role::Admin | Role::Member) => false,
        };
        if close {
            self.close_panel();
        }
    }
}

/// Onglet « Identité » de la page de réglages, s'il est affiché.
fn identity_page(panel: Option<&mut Panel>) -> Option<&mut IdentityPanel> {
    panel?.settings_mut()?.identity_mut()
}
