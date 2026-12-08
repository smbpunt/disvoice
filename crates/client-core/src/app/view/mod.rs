//! Projection du modèle en écran : ce que l'interface dessine, calculé à
//! partir du modèle et de l'état des serveurs.

mod about;
mod admin;
mod appearance;
mod channels;
mod chat;
mod home;
mod home_busy;
mod home_calm;
mod home_types;
mod library;
mod mentions;
mod modal;
mod modal_types;
mod moderation;
mod navigation;
mod panel_types;
mod panels;
mod server_items;
mod share;
mod share_types;
mod shortcuts;
mod types;
mod voice;
mod voice_types;

pub use about::{AboutView, ExportStatus, ExportView, LogsView};
pub use appearance::{AppearanceOption, AppearanceView};
pub use home_types::{
    BusyHomeView, CalmHomeView, CardVoiceView, FigureView, HomeCardView, HomeFigure, HomePage,
    HomeView, LiveRoomView, MentionEntryView, MentionMessageView, ServerChipView,
};
pub use library::{FolderView, LibraryCard, LibraryView, RenamingView};
pub use modal_types::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
};
pub use moderation::{ModerationAction, ModerationView};
pub use navigation::{CallBarView, NavTab};
pub use panel_types::{
    AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, AudioView, BanOption, BanView,
    ChannelSettingView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView,
    ParentOption, PushToTalkView, RoleChange, SettingsView, SliderView, TokenView, UserCardView,
};
pub use share_types::{
    PickerStageView, PickerView, SendingView, ShareButtonView, ShareItemView, ShareView,
    SourceItemView, ViewerView,
};
pub use shortcuts::{ShortcutRowView, ShortcutsView};
pub use types::{
    AppView, ChannelGroup, ChannelItem, ChannelKindView, ChatView, ComposerView, ConnectionBadge,
    ControlsView, FieldView, HistoryView, MainView, MessageView, OfflineView, ParticipantView,
    ServerItem, ServerMenuItem, ServerView, SuggestionView, TextSegment, VoiceBarView,
    VoiceLinkView,
};
pub use voice_types::{IconTone, ParticipantIcon, VoiceIcon};

use disvoice_protocol::{ChannelId, Role};

use super::field_text::FieldText;
use super::focus;
use super::intent::Field;
use super::model::{AppModel, Screen, Slot};
use super::panels::server_menu;
use super::states::ServerStates;
use crate::i18n::{ConnectionText, ServersLabel};
use crate::invite::Invite;
use crate::servers::ConnectionStatus;
use crate::state::ServerState;

impl AppModel {
    /// Écran à afficher.
    pub(crate) fn view(&self, states: &dyn ServerStates) -> AppView {
        let main = self.main_view(states);
        let modal = modal::view(self, states).or_else(|| panels::view(self, states));
        let (focus, focus_revision) = self.focus_target(modal.as_ref(), &main);
        AppView {
            servers: server_items::items(self, states),
            tab: navigation::tab(&main),
            focus,
            focus_revision,
            main,
            modal,
            notice: self
                .notice
                .as_ref()
                .map(|notice| notice.text(self.lang()).to_owned()),
            voice: voice::bar(self, states),
            call: navigation::call_bar(self, states),
            controls: voice::controls(self, states),
            share: share::view(self, states),
            lang: self.lang(),
            appearance: self.appearance(),
        }
    }

    fn main_view(&self, states: &dyn ServerStates) -> MainView {
        if self.screen == Screen::Servers {
            return MainView::Servers(Box::new(library::view(self, states)));
        }
        let Some(slot) = self.selected().and_then(|id| self.slot(id)) else {
            return if self.slots.is_empty() {
                MainView::Empty
            } else {
                MainView::Home(home::view(self, states))
            };
        };
        let state = states.state(slot.id);
        match (&slot.status, state) {
            (ConnectionStatus::Connected | ConnectionStatus::Reconnecting { .. }, Some(state)) => {
                let active = states
                    .active_voice()
                    .filter(|(server, _)| *server == slot.id)
                    .map(|(_, channel)| channel);
                let invite = states
                    .pinned(&slot.saved.address)
                    .map(|pin| Invite::new(slot.saved.address.clone(), pin).to_string());
                MainView::Server(Box::new(self.server_view(slot, state, active, invite)))
            }
            (
                ConnectionStatus::Connecting
                | ConnectionStatus::Connected
                | ConnectionStatus::Reconnecting { .. }
                | ConnectionStatus::Stopped(_),
                _,
            ) => MainView::Offline(OfflineView {
                server: slot.id,
                title: server_items::name(slot, state),
                status: ConnectionText::Status(slot.status.clone(), self.zone).text(self.lang()),
                can_reconnect: matches!(slot.status, ConnectionStatus::Stopped(_)),
            }),
        }
    }

    fn server_view(
        &self,
        slot: &Slot,
        state: &ServerState,
        active_voice: Option<ChannelId>,
        invite: Option<String>,
    ) -> ServerView {
        let banner = match &slot.status {
            ConnectionStatus::Reconnecting { .. } => {
                Some(ConnectionText::Status(slot.status.clone(), self.zone).text(self.lang()))
            }
            ConnectionStatus::Connecting
            | ConnectionStatus::Connected
            | ConnectionStatus::Stopped(_) => None,
        };
        let me = state
            .users()
            .iter()
            .find(|user| user.user_id == state.user_id())
            .map_or_else(
                || slot.saved.nickname.to_string(),
                |user| user.nickname.to_string(),
            );
        ServerView {
            id: slot.id,
            name: state.name().to_string(),
            banner,
            groups: channels::groups(self, slot, state, active_voice),
            chat: chat::view(self, slot, state),
            me,
            admin: state.role() == Role::Admin,
            role: ServersLabel::Role(state.role())
                .text(self.lang())
                .to_owned(),
            menu: (self.server_menu == Some(slot.id))
                .then(|| server_menu(state.role(), invite.is_some())),
            invite,
        }
    }
}

impl AppView {
    /// Texte d'un champ affiché, pour synchroniser le widget qui l'édite.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        match (field, &self.modal, &self.main) {
            (Field::Host, Some(ModalView::AddServer(form)), _) => Some(&form.host),
            (Field::Port, Some(ModalView::AddServer(form)), _) => Some(&form.port),
            (Field::Nickname, Some(ModalView::AddServer(form)), _) => Some(&form.nickname),
            (Field::Password, Some(ModalView::AddServer(form)), _) => Some(&form.password),
            (Field::PromptPassword, Some(ModalView::Password(prompt)), _) => Some(&prompt.password),
            (Field::Composer, _, MainView::Server(server)) => {
                server.chat.as_ref().map(|chat| &chat.composer.draft)
            }
            (Field::IdentityPath, Some(ModalView::Settings(settings)), _) => match &**settings {
                SettingsView::Identity(identity) => Some(&identity.path),
                SettingsView::Audio(_)
                | SettingsView::Shortcuts(_)
                | SettingsView::Appearance(_)
                | SettingsView::About(_) => None,
            },
            (Field::AdminToken, Some(ModalView::AdminToken(token)), _) => Some(&token.token),
            (field, Some(ModalView::Admin(admin)), _) => admin_field(admin, field),
            (Field::FolderName, None, MainView::Servers(library)) => library
                .folders
                .iter()
                .find_map(|folder| folder.renaming.as_ref().map(|renaming| &renaming.name)),
            (
                Field::Host
                | Field::Port
                | Field::Nickname
                | Field::Password
                | Field::PromptPassword
                | Field::Composer
                | Field::IdentityPath
                | Field::AdminToken
                | Field::NewCategory
                | Field::NewChannel
                | Field::Rename
                | Field::ServerName
                | Field::ServerPassword
                | Field::BanDuration
                | Field::FolderName,
                _,
                _,
            ) => None,
        }
    }
}

/// Champ du menu d'administration.
fn admin_field(admin: &AdminView, field: Field) -> Option<&FieldView> {
    match field {
        Field::NewCategory => Some(&admin.new_category),
        Field::NewChannel => Some(&admin.new_channel),
        Field::Rename => admin.rename.as_ref(),
        Field::ServerName => Some(&admin.server_name),
        Field::ServerPassword => Some(&admin.server_password),
        Field::BanDuration => admin.ban.as_ref().and_then(|ban| ban.custom.as_ref()),
        Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
        | Field::FolderName => None,
    }
}

impl AppModel {
    /// Champ à activer et numéro de son dernier déplacement par Tab : champ
    /// du formulaire affiché (F71), sinon la zone d'écriture si l'on peut
    /// écrire.
    fn focus_target(&self, modal: Option<&ModalView>, main: &MainView) -> (Option<Field>, u64) {
        if let Some(form) = self.keyboard_form() {
            return focus::current(form, self.focus_moved);
        }
        let composer = match (modal, main) {
            (None, MainView::Server(server)) => server
                .chat
                .as_ref()
                .filter(|chat| chat.composer.enabled)
                .map(|_| Field::Composer),
            (Some(_), _)
            | (
                None,
                MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_),
            ) => None,
        };
        (composer, 0)
    }
}

/// Champ du modèle tel que l'interface le reçoit.
fn field_view(field: &FieldText) -> FieldView {
    FieldView {
        text: field.text().to_owned(),
        revision: field.revision(),
        cursor: None,
    }
}

/// Compteur de non-lus affiché : rien à zéro, plafonné à « 99+ ».
fn badge(count: u64) -> Option<String> {
    match count {
        0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".to_owned()),
    }
}
