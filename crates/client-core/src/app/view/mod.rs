//! Projection of the model into a screen: what the interface draws, computed
//! from the model and the servers' state.

mod about;
mod actions;
mod admin;
mod appearance;
mod attachments;
mod call;
mod call_types;
mod channels;
mod chat;
mod draft_files;
mod excerpt;
mod gif_types;
mod gifs;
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
mod pins;
mod presence;
mod reactions;
mod replies;
mod rich;
mod search;
mod server;
mod server_items;
mod server_types;
mod share;
mod share_types;
mod shortcuts;
mod side;
mod storage;
mod storage_types;
mod transfers;
mod types;
mod voice;
mod voice_types;

pub use about::{AboutView, ExportStatus, ExportView, LogsView};
pub use actions::{ActionEffect, MessageAction, MessageActionView};
pub use appearance::{AppearanceOption, AppearanceView, DownloadFolderView, GifAutoplayView};
pub use attachments::{
    AttachmentsView, ImageViewerView, Motion as PictureMotion, PictureView, ThumbnailView,
    WholeView,
};
pub use call_types::{CallShareView, CallView, MemberView, MembersView, ShareStage};
pub use draft_files::DraftFileView;
/// Pinned and right column (F183, F217 to F219).
pub use excerpt::{ExcerptLook, ExcerptPart};
/// GIF library (F250 to F252).
pub use gif_types::{
    AdminGifsView, GifCellView, GifListBody, GifListFooter, GifListView, GifPickerView, GifTabView,
};
pub use home_types::{
    BusyHomeView, CalmHomeView, CardVoiceView, FigureView, HomeCardView, HomeFigure, HomePage,
    HomeView, LiveRoomView, MentionEntryView, MentionMessageView, ServerChipView,
};
pub use library::{FolderView, LibraryCard, LibraryView, RenamingView};
pub use modal_types::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
};
pub use moderation::{ModerationAction, ModerationView};
pub use navigation::{CallBarView, NavTab, TitleBarView};
pub use panel_types::{
    AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, AudioView, BanOption, BanView,
    ChannelSettingView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView,
    ParentOption, PushToTalkView, RoleChange, SettingsView, SliderView, TokenView, UserCardView,
};
pub use pins::{MessagePinView, PinItemView, PinsBody, PinsView};
pub use presence::{StatusChoiceView, StatusMenuView};
pub use reactions::{
    ActionView, CategoryTabView, ChipView, EmojiCellView, EmojiPickerView, GridKey, PickerContent,
    ReactionsView, TipView,
};
pub use replies::{QuoteView, ReplyBandView, ReplyNoticeView};
pub use rich::{Emphasis, Look, NumberedLine, RichBlock, RichLine, RichText, Run};
/// Search (F220 to F224).
pub use search::{
    SearchBarView, SearchBody, SearchFailureView, SearchItemView, SearchMore, SearchScopeView,
    SearchView,
};
pub use server_types::{
    CenterView, ChannelGroup, ChannelItem, ChannelKindView, ChatCall, ServerMenuItem, ServerView,
};
pub use share_types::{
    PickerStageView, PickerView, SendingView, ShareButtonView, ShareItemView, ShareView,
    SourceItemView, ViewerView,
};
pub use shortcuts::{ShortcutRowView, ShortcutsView};
pub use side::SideView;
pub use storage_types::{
    RemovalView, RetentionEditView, RetentionOptionView, StorageAlertView, StorageChannelView,
    StorageFiguresView, StorageLimitsView, StorageLineView, StorageView, StoredFileView,
    TotalQuotaView,
};
pub use transfers::{
    ComposerFilesView, DownloadStage, DownloadView, EditFileView, MessageFileView,
    OutgoingFileView, OutgoingView,
};
pub use types::{
    AppView, ChatView, ComposerView, ConnectionBadge, ControlsView, FieldView, HistoryView,
    MainView, MessageView, NicknameNoteView, OfflineView, ParticipantView, ServerItem,
    SuggestionView, ToolbarButtonView, VoiceBarView, VoiceLinkView,
};
pub use voice_types::{CallStatus, IconTone, ParticipantIcon, StatusTone, VoiceIcon};

use super::field_text::FieldText;
use super::focus;
use super::intent::Field;
use super::model::{AppModel, Screen};
use super::states::ServerStates;
use crate::i18n::ConnectionText;
use crate::invite::Invite;
use crate::servers::ConnectionStatus;

impl AppModel {
    /// Screen to display.
    pub(crate) fn view(&self, states: &dyn ServerStates) -> AppView {
        let modal = modal::view(self, states).or_else(|| panels::view(self, states));
        let share = share::view(self, states);
        // The share's image hides under what the root paints
        // on top, deduced from the view itself.
        let covered = covers(modal.as_ref(), share.picker.as_ref());
        let in_call = share::in_call(self, share.viewer.as_ref(), covered);
        let main = self.main_view(states, in_call.as_ref());
        let (focus, focus_revision) = self.focus_target(modal.as_ref(), &main);
        let title_bar = navigation::title_bar(self, &main);
        AppView {
            servers: server_items::items(self, states),
            me: title_bar.tab().and_then(|_| home::my_monogram(self)),
            my_status: self.status_now(states),
            title_bar,
            focus,
            focus_revision,
            focus_arrival: self.focus_arrival(focus, focus_revision),
            main,
            modal,
            notice: self
                .notice
                .as_ref()
                .map(|notice| notice.text(self.lang()).to_owned()),
            nickname_notes: navigation::nickname_notes(self),
            voice: voice::bar(self, states),
            call: navigation::call_bar(self, states),
            controls: voice::controls(self, states),
            share,
            lang: self.lang(),
            appearance: self.appearance(),
        }
    }

    fn main_view(&self, states: &dyn ServerStates, in_call: Option<&share::InCall>) -> MainView {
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
                let invite = states
                    .pinned(&slot.saved.address)
                    .map(|pin| Invite::new(slot.saved.address.clone(), pin).to_string());
                let server = self.server_view(slot, state, states, invite, in_call);
                MainView::Server(Box::new(server))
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
}

/// Does the root paint something over the main window:
/// blocking window or panel ([`ModalView`]), source picker
/// ([`PickerView`])? A single rule, for the root
/// ([`AppView::covered`]) and for the share's image, which would go in front
/// (F185).
fn covers(modal: Option<&ModalView>, picker: Option<&PickerView>) -> bool {
    modal.is_some() || picker.is_some()
}

impl AppView {
    /// Is the watched share's image on screen, in the centre of the call
    /// view (F185)? Outside the call view, under a blocking window
    /// or fullscreen, no: the share continues without it.
    pub fn share_in_call(&self) -> bool {
        let MainView::Server(server) = &self.main else {
            return false;
        };
        match &server.center {
            CenterView::Call(call) => call
                .share
                .as_ref()
                .is_some_and(|share| share.stage == ShareStage::Video),
            CenterView::Chat(_) | CenterView::NoChannel => false,
        }
    }

    /// Something is painted over the main window: blocking window,
    /// panel, source picker or image viewer. The share's image is
    /// then removed from the call view (F185).
    pub fn covered(&self) -> bool {
        covers(self.modal.as_ref(), self.share.picker.as_ref()) || self.image_viewer().is_some()
    }

    /// Do ← and → go to the image viewer (F242)? Not while a window or
    /// the source picker is drawn over it: they take the keys first.
    pub fn viewer_takes_keys(&self) -> bool {
        self.image_viewer().is_some() && !covers(self.modal.as_ref(), self.share.picker.as_ref())
    }

    /// The image viewer of the displayed chat, if open (F242).
    pub fn image_viewer(&self) -> Option<&ImageViewerView> {
        match &self.main {
            MainView::Server(server) => server.chat()?.viewer.as_ref(),
            MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => {
                None
            }
        }
    }

    /// Text of a displayed field, to synchronize the widget that edits it.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        match (field, &self.modal, &self.main) {
            (Field::Host, Some(ModalView::AddServer(form)), _) => Some(&form.host),
            (Field::Port, Some(ModalView::AddServer(form)), _) => Some(&form.port),
            (Field::Nickname, Some(ModalView::AddServer(form)), _) => Some(&form.nickname),
            (Field::Password, Some(ModalView::AddServer(form)), _) => Some(&form.password),
            (Field::PromptPassword, Some(ModalView::Password(prompt)), _) => Some(&prompt.password),
            (Field::Composer, _, MainView::Server(server)) => {
                server.chat().map(|chat| &chat.composer.draft)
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
            (Field::EmojiSearch, None, MainView::Server(server)) => server
                .chat()
                .and_then(|chat| chat.picker.as_ref())
                .map(|picker| &picker.search),
            (Field::Search, None, MainView::Server(_)) => match &self.title_bar {
                TitleBarView::Search(bar) => Some(&bar.query),
                TitleBarView::Navigation(_) | TitleBarView::Blank => None,
            },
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
                | Field::FolderName
                | Field::EmojiSearch
                | Field::Search
                | Field::GifName
                | Field::StorageMaxFile
                | Field::StorageTotalQuota
                | Field::StorageMemberQuota
                | Field::StorageAlertPercent
                | Field::CleanupDays,
                _,
                _,
            ) => None,
        }
    }
}

/// Admin menu field.
fn admin_field(admin: &AdminView, field: Field) -> Option<&FieldView> {
    match field {
        Field::NewCategory => Some(&admin.new_category),
        Field::NewChannel => Some(&admin.new_channel),
        Field::Rename => admin.rename.as_ref(),
        Field::ServerName => Some(&admin.server_name),
        Field::ServerPassword => Some(&admin.server_password),
        Field::BanDuration => admin.ban.as_ref().and_then(|ban| ban.custom.as_ref()),
        Field::GifName => admin.gifs.as_ref().and_then(|gifs| gifs.rename.as_ref()),
        Field::StorageMaxFile
        | Field::StorageTotalQuota
        | Field::StorageMemberQuota
        | Field::StorageAlertPercent
        | Field::CleanupDays => admin
            .storage
            .as_ref()
            .and_then(|storage| storage.field(field)),
        Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
        | Field::FolderName
        | Field::EmojiSearch
        | Field::Search => None,
    }
}

impl AppModel {
    /// Field to activate and number of its last Tab move: field
    /// of the displayed form (F71), otherwise the search of the open emoji
    /// picker (F203), otherwise the composer if one can
    /// write.
    fn focus_target(&self, modal: Option<&ModalView>, main: &MainView) -> (Option<Field>, u64) {
        if let Some(form) = self.keyboard_form() {
            return focus::current(form, self.focus_moved);
        }
        let composer = match (modal, main) {
            (None, MainView::Server(server)) => server
                .chat()
                // The image viewer takes the keys (← →, F242).
                .filter(|chat| chat.composer.enabled && chat.viewer.is_none())
                .map(|chat| match chat.picker {
                    Some(_) => Field::EmojiSearch,
                    None => Field::Composer,
                }),
            (Some(_), _)
            | (
                None,
                MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_),
            ) => None,
        };
        // Each opening of the picker has its number: focus returns to
        // its search even when it reopens right after closing. The composer
        // takes focus back at each closing of the search
        // (F220), wherever the user clicked.
        let opened = match composer {
            Some(Field::EmojiSearch) => self.reacting.picker.as_ref().map_or(0, |p| p.opened()),
            _ => self.side.search.closes(),
        };
        (composer, opened)
    }
}

/// Model field as the interface receives it.
fn field_view(field: &FieldText) -> FieldView {
    FieldView {
        text: field.text().to_owned(),
        revision: field.revision(),
        cursor: None,
        anchor: None,
        rewrite: field.rewrite(),
    }
}

/// Unread counter displayed: nothing at zero, capped at "99+".
fn badge(count: u64) -> Option<String> {
    match count {
        0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".to_owned()),
    }
}
