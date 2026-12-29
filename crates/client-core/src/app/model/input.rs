//! Input: which actions go through depending on what is open, text of
//! the fields, Enter, Tab and Shift+Tab, Esc and click outside a popup.

mod accepts;

use super::super::command::Command;
use super::super::dismiss::{self, OutsideClick};
use super::super::focus::{self, Direction, FocusArrival, FocusMove, Form};
use super::super::form::FormStage;
use super::super::intent::{Field, Intent, PlaybackIntent, SelectIntent, WebcamIntent};
use super::super::modal::Modal;
use super::super::panels::Panel;
use super::super::panels::settings::SettingsPage;
use super::super::states::ServerStates;
use super::groups::GroupPanel;
use super::{AppModel, Screen};
use accepts::{always_accepted, modal_accepts, same_rights_as};

impl AppModel {
    /// Is the action possible with what is open on screen?
    pub(super) fn accepts(&self, intent: &Intent) -> bool {
        if let Some(same) = same_rights_as(intent) {
            return self.accepts(&same);
        }
        // A dropdown opens where what it offers can be chosen: not under a
        // window that has just come over it (F484).
        if let Intent::Select(SelectIntent::Open(list)) = intent {
            return list.choices.iter().flatten().all(|c| self.accepts(c));
        }
        // Drawn over everything else, a panel or a window that comes under it
        // does not take its actions away. Closing it must always go through:
        // it would leave a camera on (F486).
        if let Intent::Launcher(_) | Intent::Webcam(WebcamIntent::Choose { .. }) | Intent::Cancel =
            intent
            && self.launcher.is_some()
        {
            return true;
        }
        if always_accepted(intent) {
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
            (None, None) if self.playback.asked.is_some() => matches!(
                intent,
                Intent::Playback(PlaybackIntent::Agree | PlaybackIntent::Decline)
                    | Intent::Cancel
                    | Intent::DismissOutside
            ),
            (None, None) => self
                .panel
                .as_ref()
                .is_none_or(|panel| panel.accepts(intent)),
        }
    }

    /// The text of a field changed.
    pub(super) fn edit(
        &mut self,
        field: Field,
        text: String,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match field {
            Field::Composer => {
                let before = self.composer.draft().text().to_owned();
                self.composer.edited(text);
                return self.draft_typed(&before, states);
            }
            Field::MemberQuery => return self.picker_typed(text),
            Field::PromptPassword => self.prompt_typed(text),
            Field::Host | Field::Port | Field::Nickname | Field::Password => {
                self.form_typed(field, text);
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
            | Field::CleanupDays
            | Field::CleanupDirectDays
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => self.admin_typed(field, text),
            Field::MemberNickname => self.edit_card_nickname(text),
            Field::FolderName => self.shelf.edit_name(text),
            Field::GroupName => self.group_name_typed(text),
            Field::EmojiSearch => self.search_emoji(text),
            Field::Search => self.side.search.bar.edited(text),
        }
        Vec::new()
    }

    /// The password asked again changed (F66).
    fn prompt_typed(&mut self, text: String) {
        if let Some(Modal::Password(prompt)) = self.modals.front_mut() {
            prompt.password.edited(text);
        }
    }

    /// A field of the add-server form changed, while it is edited.
    fn form_typed(&mut self, field: Field, text: String) {
        if let Some(form) = self.form.as_mut()
            && form.stage == FormStage::Editing
        {
            form.edit(field, text, &mut self.revisions);
        }
    }

    /// A field of the administration panel changed.
    fn admin_typed(&mut self, field: Field, text: String) {
        if let Some(Panel::Admin(panel)) = self.panel.as_mut()
            && let Some(target) = panel.field_mut(field)
        {
            target.edited(text);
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
                Some(
                    Modal::Fingerprint(_)
                    | Modal::InviteMismatch(_)
                    | Modal::ConfirmRemoval(_)
                    | Modal::ConfirmLeave(..)
                    | Modal::ConfirmRemove(..)
                    | Modal::ServerPhoto(_)
                    | Modal::OpenLink(_),
                ),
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
                    | SettingsPage::Notifications
                    | SettingsPage::Appearance
                    | SettingsPage::About => None,
                },
                Some(Panel::Admin(admin)) => Some(admin.form()),
                Some(Panel::Token(_)) => Some(Form::AdminToken),
                Some(Panel::MemberCard(card)) => card.form(),
                Some(Panel::Music(_)) => None,
                Some(Panel::Group(group)) => Some(match group.as_ref() {
                    GroupPanel::Pick(_) => Form::MemberPicker,
                    GroupPanel::Name(_) => Form::GroupName,
                }),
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
        if self.modals.front().is_none() && self.form.is_none() && self.decline_agreement() {
            return Vec::new();
        }
        let popup = dismiss::shown(self.modals.front(), self.form.as_ref(), self.panel.as_ref());
        let card_in_front = self.modals.front().is_none() && self.form.is_none();
        match popup.map(dismiss::outside_click) {
            // A click beside it does not lose the theme chosen (F506).
            Some(OutsideClick::Close) if card_in_front && self.offers_server_theme() => Vec::new(),
            Some(OutsideClick::Close) if card_in_front && self.card().is_some() => {
                self.close_panel();
                Vec::new()
            }
            Some(OutsideClick::Close) => self.cancel(states),
            Some(OutsideClick::Ignore) | None => Vec::new(),
        }
    }

    /// Esc: launcher, password or confirmation window,
    /// form, panel (first what it has in progress), each drawn over the
    /// image viewer, then the image viewer (F242),
    /// emoji picker (F203), the question over a queue (F562), then, displayed chat, results of a title (F517),
    /// edit of a message, then reply band (F211).
    pub(super) fn cancel(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.launcher.is_some() {
            return self.close_launcher();
        }
        if let Some(
            Modal::Password(_)
            | Modal::ConfirmRemoval(_)
            | Modal::ConfirmLeave(..)
            | Modal::ConfirmRemove(..)
            | Modal::InviteMismatch(_)
            | Modal::OpenLink(_),
        ) = self.modals.front()
        {
            self.modals.pop();
            return Vec::new();
        }
        if self.cancel_server_photo() {
            return Vec::new();
        }
        if let Some(form) = self.form.take() {
            return match form.stage {
                FormStage::Connecting(server, _) => vec![Command::Remove(server)],
                FormStage::Editing | FormStage::Submitted => Vec::new(),
            };
        }
        if self.decline_agreement() {
            return Vec::new();
        }
        if self.panel.is_some() {
            self.cancel_panel();
            return Vec::new();
        }
        if self.viewer_open() {
            return self.close_viewer();
        }
        if self.screen == Screen::Servers && self.shelf.cancel() {
            return Vec::new();
        }
        if self.reacting.close_picker() || self.playback.clearing.take().is_some() {
            return Vec::new();
        }
        // Results of a title (F517), edit, then reply band (F211): nothing
        // that is not visible, behind the call view for example.
        if self.chat_shown(states).is_none() {
            return Vec::new();
        }
        self.cancel_in_chat();
        Vec::new()
    }

    /// Closes the agreement of the YouTube videos (F531), if it is asked for:
    /// nothing is loaded.
    fn decline_agreement(&mut self) -> bool {
        self.playback.asked.take().is_some()
    }

    /// Esc in a panel: first what it has in progress, then the panel.
    fn cancel_panel(&mut self) {
        let handled = match self.panel.as_mut() {
            Some(Panel::Admin(admin)) => admin.cancel() || self.cancel_server_theme(),
            Some(Panel::Settings(settings)) => settings.cancel() || self.cancel_theme_question(),
            Some(Panel::MemberCard(card)) => card.cancel(),
            Some(Panel::Token(_) | Panel::Music(_) | Panel::Group(_)) | None => false,
        };
        if !handled {
            self.close_panel();
        }
    }

    /// Closes the open panel; if it was the audio tab, the microphone test
    /// is stopped by [`AppModel::handle_intent`].
    pub(super) fn close_panel(&mut self) {
        self.appearance_left();
        self.panel = None;
    }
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
