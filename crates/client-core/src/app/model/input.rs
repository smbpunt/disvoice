//! Saisie : quelles actions passent selon ce qui est ouvert, texte des
//! champs, Entrée et Échap.

use super::super::command::Command;
use super::super::form::FormStage;
use super::super::intent::{AdminIntent, Field, Intent};
use super::super::modal::Modal;
use super::super::panels::{Panel, SettingsPanel};
use super::super::states::ServerStates;
use super::AppModel;

impl AppModel {
    /// L'action est-elle possible avec ce qui est ouvert à l'écran ?
    pub(super) fn accepts(&self, intent: &Intent) -> bool {
        match (self.modals.front(), &self.form) {
            (Some(Modal::Fingerprint(_)), _) => {
                matches!(intent, Intent::TrustCertificate | Intent::RejectCertificate)
            }
            (Some(Modal::Password(_)), _) => matches!(
                intent,
                Intent::Edit(Field::PromptPassword, _)
                    | Intent::Submit(Field::PromptPassword)
                    | Intent::ConfirmPassword
                    | Intent::Cancel
            ),
            (None, Some(_)) => matches!(
                intent,
                Intent::Edit(
                    Field::Host | Field::Port | Field::Nickname | Field::Password,
                    _
                ) | Intent::Submit(Field::Host | Field::Port | Field::Nickname | Field::Password)
                    | Intent::ConfirmAddServer
                    | Intent::Cancel
            ),
            (None, None) => self
                .panel
                .as_ref()
                .is_none_or(|panel| panel.accepts(intent)),
        }
    }

    /// Le texte d'un champ a changé.
    pub(super) fn edit(&mut self, field: Field, text: String) -> Vec<Command> {
        self.edit_text(field, text);
        Vec::new()
    }

    fn edit_text(&mut self, field: Field, text: String) {
        match field {
            Field::Composer => self.composer.edited(text),
            Field::PromptPassword => {
                if let Some(Modal::Password(prompt)) = self.modals.front_mut() {
                    prompt.password.edited(text);
                }
            }
            Field::Host | Field::Port | Field::Nickname | Field::Password => {
                if let Some(form) = self.form.as_mut()
                    && form.stage == FormStage::Editing
                {
                    form.edit(field, text);
                }
            }
            Field::IdentityPath => {
                if let Some(panel) = self.settings_mut().and_then(SettingsPanel::identity_mut) {
                    panel.path.edited(text);
                }
            }
            Field::AdminToken => {
                if let Some(Panel::Token(panel)) = self.panel.as_mut() {
                    panel.token.edited(text);
                }
            }
            Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration => {
                if let Some(Panel::Admin(panel)) = self.panel.as_mut()
                    && let Some(target) = panel.field_mut(field)
                {
                    target.edited(text);
                }
            }
        }
    }

    /// Entrée dans un champ.
    pub(super) fn submit(&mut self, field: Field, states: &dyn ServerStates) -> Vec<Command> {
        let admin = |action| Intent::Admin(action);
        let intent = match field {
            Field::Composer => return self.send_draft(states),
            Field::PromptPassword => return self.confirm_password(),
            Field::Host | Field::Port | Field::Nickname | Field::Password => {
                return self.confirm_add_server();
            }
            // Exporter ou importer : à l'utilisateur de choisir.
            Field::IdentityPath => return Vec::new(),
            Field::AdminToken => return self.redeem_token(),
            Field::NewCategory => admin(AdminIntent::CreateCategory),
            Field::NewChannel => admin(AdminIntent::CreateChannel),
            Field::Rename => admin(AdminIntent::ConfirmRename),
            Field::ServerName => admin(AdminIntent::RenameServer),
            Field::ServerPassword => admin(AdminIntent::SetPassword),
            Field::BanDuration => admin(AdminIntent::ConfirmBan),
        };
        self.dispatch(intent, states)
    }

    /// Échap : fenêtre de mot de passe, formulaire, panneau (d'abord ce
    /// qu'il a en cours), puis modification d'un message.
    pub(super) fn cancel(&mut self) -> Vec<Command> {
        if let Some(Modal::Password(_)) = self.modals.front() {
            self.modals.pop();
            return Vec::new();
        }
        if let Some(form) = self.form.take() {
            return match form.stage {
                FormStage::Connecting(server, _) => vec![Command::Remove(server)],
                FormStage::Editing | FormStage::Submitted => Vec::new(),
            };
        }
        if let Some(panel) = self.panel.as_mut() {
            let handled = match panel {
                Panel::Admin(admin) => admin.cancel(),
                Panel::Settings(settings) => settings.cancel(),
                Panel::Token(_) | Panel::User(_) => false,
            };
            if !handled {
                self.close_panel();
            }
            return Vec::new();
        }
        self.composer.cancel_edit(&mut self.revisions);
        Vec::new()
    }

    /// Ferme le panneau ouvert ; sans panneau des réglages, le test du
    /// micro s'arrête.
    pub(super) fn close_panel(&mut self) {
        self.panel = None;
    }
}
