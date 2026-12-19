//! Input: which actions go through depending on what is open, text of
//! the fields, Enter, Tab and Shift+Tab, Esc and click outside a popup.

use super::super::command::Command;
use super::super::dismiss::{self, OutsideClick};
use super::super::focus::{self, Direction, FocusArrival, FocusMove, Form};
use super::super::form::FormStage;
use super::super::intent::{Field, Intent};
use super::super::modal::Modal;
use super::super::panels::Panel;
use super::super::panels::settings::SettingsPage;
use super::super::states::ServerStates;
use super::{AppModel, Screen, share_viewer};

impl AppModel {
    /// Is the action possible with what is open on screen?
    pub(super) fn accepts(&self, intent: &Intent) -> bool {
        if let Some(same) = same_rights_as(intent) {
            return self.accepts(&same);
        }
        // A clicked link arrives at any time: the model decides (F105).
        // The windows of the watched share are not under the popups of the
        // main window (F154).
        // What the system says (appearance) always goes through. The release
        // of a slider too: it only records a value already
        // applied, a popup opened in the meantime must not lose it.
        // The thread's position (F214) is a fact, reported at any time.
        // Quitting (F356) and the icon's menu (F352) always go through: the
        // window may be hidden behind its popups.
        if matches!(
            intent,
            Intent::OpenInvite(_)
                | Intent::SystemAppearance(_)
                | Intent::ReleaseSlider(_)
                | Intent::Quit
                | Intent::Desktop(super::super::intent::DesktopIntent::Tray(_))
        ) || intent.reports_drawing()
            || share_viewer::from_viewer_windows(intent)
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

    /// The text of a field changed.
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
            Field::IdentityPath
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink => self.profile_typed(field, text),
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
            | Field::BanDuration
            | Field::GifName
            | Field::StorageMaxFile
            | Field::StorageTotalQuota
            | Field::StorageMemberQuota
            | Field::StorageAlertPercent
            | Field::CleanupDays => {
                if let Some(Panel::Admin(panel)) = self.panel.as_mut()
                    && let Some(target) = panel.field_mut(field)
                {
                    target.edited(text);
                }
            }
            Field::MemberNickname => self.edit_card_nickname(text),
            Field::FolderName => self.shelf.edit_name(text),
            Field::EmojiSearch => self.search_emoji(text),
            Field::Search => self.side.search.bar.edited(text),
        }
    }

    /// Enter in a field: validates its form (F72).
    pub(super) fn submit(&mut self, field: Field, states: &dyn ServerStates) -> Vec<Command> {
        match focus::on_enter(field) {
            Some(intent) => self.dispatch(intent, states),
            None => Vec::new(),
        }
    }

    /// Displayed form, as the keyboard walks through it (F71).
    pub(crate) fn keyboard_form(&self) -> Option<Form> {
        match (self.modals.front(), &self.form) {
            (Some(Modal::Password(_)), _) => Some(Form::Password),
            (
                Some(Modal::Fingerprint(_) | Modal::InviteMismatch(_) | Modal::ConfirmRemoval(_)),
                _,
            ) => None,
            (None, Some(_)) => Some(Form::AddServer),
            (None, None) => match self.panel.as_ref() {
                // Folder being renamed on "Your servers" (F176).
                None => (self.screen == Screen::Servers && self.shelf.renaming.is_some())
                    .then_some(Form::FolderName),
                Some(Panel::Settings(settings)) => match settings.page {
                    SettingsPage::Profile(ref page) => Some(Form::Profile(page.entry())),
                    SettingsPage::Audio
                    | SettingsPage::Shortcuts(_)
                    | SettingsPage::Appearance
                    | SettingsPage::About => None,
                },
                Some(Panel::Admin(admin)) => Some(admin.form()),
                Some(Panel::Token(_)) => Some(Form::AdminToken),
                Some(Panel::MemberCard(card)) => card.form(),
            },
        }
    }

    /// How the focus reached `focus`, active field of move `revision`:
    /// by Tab only if that move is the one the form shows (F276).
    pub(crate) fn focus_arrival(&self, focus: Option<Field>, revision: u64) -> FocusArrival {
        self.keyboard_form()
            .and(self.focus_moved)
            .filter(|moved| Some(moved.field) == focus && moved.revision == revision)
            .map_or(FocusArrival::Placed, |moved| moved.arrival)
    }

    /// Tab or Shift+Tab from `from` (F71).
    pub(super) fn move_focus(&mut self, from: Field, direction: Direction) -> Vec<Command> {
        if let Some(form) = self.keyboard_form()
            && let Some(field) = focus::step(form, from, direction)
        {
            self.focus_moved = Some(FocusMove {
                form,
                field,
                revision: self.revisions.next(),
                arrival: tab_arrival(from, field),
            });
        }
        Vec::new()
    }

    /// Click outside the displayed popup (F68, F69): closes like Esc an
    /// untouched popup; a member's card closes whatever its step (F306).
    pub(super) fn dismiss_outside(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let popup = dismiss::shown(self.modals.front(), self.form.as_ref(), self.panel.as_ref());
        let card_in_front = self.modals.front().is_none() && self.form.is_none();
        match popup.map(dismiss::outside_click) {
            Some(OutsideClick::Close) if card_in_front && self.card().is_some() => {
                self.close_panel();
                Vec::new()
            }
            Some(OutsideClick::Close) => self.cancel(states),
            Some(OutsideClick::Ignore) | None => Vec::new(),
        }
    }

    /// Esc: share source picker, password or confirmation window,
    /// form, panel (first what it has in progress), each drawn over the
    /// image viewer, then the image viewer (F242),
    /// emoji picker (F203), then, displayed chat, edit of a
    /// message, then reply band (F211).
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
                Panel::MemberCard(card) => card.cancel(),
                Panel::Token(_) => false,
            };
            if !handled {
                self.close_panel();
            }
            return Vec::new();
        }
        if self.viewer_open() {
            return self.close_viewer();
        }
        if self.screen == Screen::Servers && self.shelf.cancel() {
            return Vec::new();
        }
        if self.reacting.close_picker() {
            return Vec::new();
        }
        // Edit of a message, then reply band (F211): nothing
        // that is not visible, behind the call view for example.
        if self.chat_shown(states).is_none() {
            return Vec::new();
        }
        if !self.composer.cancel_edit(&mut self.revisions) {
            self.composer.cancel_reply();
        }
        Vec::new()
    }

    /// Closes the open panel; if it was the audio tab, the microphone test
    /// is stopped by [`AppModel::handle_intent`].
    pub(super) fn close_panel(&mut self) {
        self.panel = None;
    }
}

/// Action that goes through wherever another goes through: Tab, the arrows and the
/// cursor where Enter goes through in this field; a proposed nickname and a
/// formatting button, where the composer goes through (F113, F195).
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

/// Tab from `from` that led to `to`: it arrives from another field, or
/// stays in the only field of the form, which then changes nothing (F276).
fn tab_arrival(from: Field, to: Field) -> FocusArrival {
    if from == to {
        FocusArrival::Placed
    } else {
        FocusArrival::Tab
    }
}

/// Only the actions of the open popup go through.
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
