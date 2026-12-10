//! Saisie : quelles actions passent selon ce qui est ouvert, texte des
//! champs, Entrée, Tab et Maj+Tab, Échap et clic hors d'une popup.

use super::super::command::Command;
use super::super::dismiss::{self, OutsideClick};
use super::super::focus::{self, Direction, FocusMove, Form};
use super::super::form::FormStage;
use super::super::intent::{Field, Intent};
use super::super::modal::Modal;
use super::super::panels::settings::SettingsPage;
use super::super::panels::{Panel, SettingsPanel};
use super::super::states::ServerStates;
use super::{AppModel, Screen, share_viewer};

impl AppModel {
    /// L'action est-elle possible avec ce qui est ouvert à l'écran ?
    pub(super) fn accepts(&self, intent: &Intent) -> bool {
        if let Some(same) = same_rights_as(intent) {
            return self.accepts(&same);
        }
        // Un lien cliqué arrive à tout moment : le modèle décide (F105).
        // Les fenêtres du partage regardé ne sont pas sous les popups de la
        // fenêtre principale (F154).
        // Ce que dit le système (apparence) passe toujours. Le relâchement
        // d'un curseur aussi : il n'enregistre qu'une valeur déjà
        // appliquée, une popup ouverte entre-temps ne doit pas la perdre.
        // La place du fil (F214) est un fait, rapporté à tout moment.
        if matches!(
            intent,
            Intent::OpenInvite(_)
                | Intent::SystemAppearance(_)
                | Intent::ReleaseSlider(_)
                | Intent::ThreadScrolled(_)
        ) || share_viewer::from_viewer_windows(intent)
        {
            return true;
        }
        match (self.modals.front(), &self.form) {
            (Some(modal), _) => modal_accepts(modal, intent),
            (None, Some(_)) => match intent {
                Intent::Edit(field, _) | Intent::Submit(field) => {
                    focus::fields(Form::AddServer).contains(field)
                }
                other => matches!(
                    other,
                    Intent::ConfirmAddServer | Intent::Cancel | Intent::DismissOutside
                ),
            },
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
                    form.edit(field, text, &mut self.revisions);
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
            Field::FolderName => self.shelf.edit_name(text),
            Field::EmojiSearch => self.search_emoji(text),
            Field::Search => self.side.search.bar.edited(text),
        }
    }

    /// Entrée dans un champ : valide son formulaire (F72).
    pub(super) fn submit(&mut self, field: Field, states: &dyn ServerStates) -> Vec<Command> {
        match focus::on_enter(field) {
            Some(intent) => self.dispatch(intent, states),
            None => Vec::new(),
        }
    }

    /// Formulaire affiché, tel que le clavier le parcourt (F71).
    pub(crate) fn keyboard_form(&self) -> Option<Form> {
        match (self.modals.front(), &self.form) {
            (Some(Modal::Password(_)), _) => Some(Form::Password),
            (
                Some(Modal::Fingerprint(_) | Modal::InviteMismatch(_) | Modal::ConfirmRemoval(_)),
                _,
            ) => None,
            (None, Some(_)) => Some(Form::AddServer),
            (None, None) => match self.panel.as_ref() {
                // Dossier en renommage sur « Vos serveurs » (F176).
                None => (self.screen == Screen::Servers && self.shelf.renaming.is_some())
                    .then_some(Form::FolderName),
                Some(Panel::Settings(settings)) => match settings.page {
                    SettingsPage::Identity(_) => Some(Form::Identity),
                    SettingsPage::Audio
                    | SettingsPage::Shortcuts(_)
                    | SettingsPage::Appearance
                    | SettingsPage::About => None,
                },
                Some(Panel::Admin(admin)) => Some(admin.form()),
                Some(Panel::Token(_)) => Some(Form::AdminToken),
                Some(Panel::User(_)) => None,
            },
        }
    }

    /// Tab ou Maj+Tab depuis `from` (F71).
    pub(super) fn move_focus(&mut self, from: Field, direction: Direction) -> Vec<Command> {
        if let Some(form) = self.keyboard_form()
            && let Some(field) = focus::step(form, from, direction)
        {
            self.focus_moved = Some(FocusMove {
                form,
                field,
                revision: self.revisions.next(),
            });
        }
        Vec::new()
    }

    /// Clic hors de la popup affichée (F68, F69) : ferme comme Échap une
    /// popup intacte.
    pub(super) fn dismiss_outside(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let popup = dismiss::shown(self.modals.front(), self.form.as_ref(), self.panel.as_ref());
        match popup.map(dismiss::outside_click) {
            Some(OutsideClick::Close) => self.cancel(states),
            Some(OutsideClick::Ignore) | None => Vec::new(),
        }
    }

    /// Échap : sélecteur de source du partage, fenêtre de mot de passe ou
    /// de confirmation, formulaire, panneau (d'abord ce qu'il a en cours),
    /// sélecteur d'emojis (F203), puis, chat affiché, modification d'un
    /// message, puis bande de réponse (F211).
    pub(super) fn cancel(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.share.picker_open() {
            return self.cancel_picker();
        }
        if let Some(Modal::Password(_) | Modal::ConfirmRemoval(_) | Modal::InviteMismatch(_)) =
            self.modals.front()
        {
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
        if self.screen == Screen::Servers && self.shelf.cancel() {
            return Vec::new();
        }
        if self.reacting.close_picker() {
            return Vec::new();
        }
        // Modification d'un message, puis bande de réponse (F211) : rien
        // de ce qui ne se voit pas, derrière la vue d'appel par exemple.
        if self.chat_shown(states).is_none() {
            return Vec::new();
        }
        if !self.composer.cancel_edit(&mut self.revisions) {
            self.composer.cancel_reply();
        }
        Vec::new()
    }

    /// Ferme le panneau ouvert ; si c'était l'onglet audio, le test du micro
    /// est arrêté par [`AppModel::handle_intent`].
    pub(super) fn close_panel(&mut self) {
        self.panel = None;
    }
}

/// Action qui passe là où en passe une autre : Tab, les flèches et le
/// curseur là où Entrée passe dans ce champ ; un pseudo proposé et un
/// bouton de mise en forme, là où passe la zone d'écriture (F113, F195).
fn same_rights_as(intent: &Intent) -> Option<Intent> {
    if let Intent::FocusNext(field)
    | Intent::FocusPrevious(field)
    | Intent::ArrowUp(field)
    | Intent::ArrowDown(field)
    | Intent::Caret(field, _) = intent
    {
        return Some(Intent::Submit(*field));
    }
    if let Intent::PickSuggestion(_) | Intent::Format(..) = intent {
        return Some(Intent::Submit(Field::Composer));
    }
    None
}

/// Seules les actions de la popup ouverte passent.
fn modal_accepts(modal: &Modal, intent: &Intent) -> bool {
    match modal {
        Modal::Fingerprint(_) => matches!(
            intent,
            Intent::TrustCertificate | Intent::RejectCertificate | Intent::DismissOutside
        ),
        Modal::InviteMismatch(_) => matches!(intent, Intent::Cancel | Intent::DismissOutside),
        Modal::Password(_) => matches!(
            intent,
            Intent::Edit(Field::PromptPassword, _)
                | Intent::Submit(Field::PromptPassword)
                | Intent::ConfirmPassword
                | Intent::Cancel
                | Intent::DismissOutside
        ),
        Modal::ConfirmRemoval(_) => matches!(
            intent,
            Intent::ConfirmRemoveServer | Intent::Cancel | Intent::DismissOutside
        ),
    }
}
