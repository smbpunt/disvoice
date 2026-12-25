//! Projection of the model into a screen: what the interface draws, computed
//! from the model and the servers' state.

mod about;
mod actions;
mod admin;
mod admin_types;
mod appearance;
mod attachments;
mod call;
mod call_types;
mod channels;
mod chat;
mod desktop;
mod direct;
mod draft_files;
mod excerpt;
mod fields;
mod friends;
mod gif_types;
mod gifs;
mod groups;
mod home;
mod home_busy;
mod home_calm;
mod home_types;
mod image_viewer;
mod launcher;
mod launcher_types;
mod library;
mod link_preview;
mod link_warning;
mod marks;
pub(crate) mod member_card;
mod mentions;
mod modal;
mod modal_types;
mod moderation;
mod mosaic;
mod navigation;
pub(crate) mod notification;
mod notifications;
mod own_share;
mod panel_types;
mod panels;
mod pins;
mod presence;
mod preview_settings;
mod priority_settings;
pub(crate) mod profile;
mod reactions;
mod replies;
mod rich;
mod search;
mod select;
mod server;
mod server_items;
mod server_photo;
mod server_types;
mod settings_cues;
mod share;
mod share_types;
mod shortcuts;
mod side;
mod storage;
mod storage_types;
mod transfers;
mod types;
mod unheard;
mod voice;
mod voice_types;
mod webcam;

pub use about::{AboutView, ExportStatus, ExportView, LogsView};
pub use actions::{ActionEffect, MessageAction, MessageActionView};
pub use admin_types::{
    AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, BanOption, BanView,
    ChannelSettingView, ParentOption, RoleChange,
};
pub use appearance::{AppearanceOption, AppearanceView, CheckboxView, DownloadFolderView};
pub use attachments::{AttachmentsView, Motion as PictureMotion, PictureView, ThumbnailView};
pub use call_types::{CallView, MemberMenuView, MemberView, MembersView};
pub use desktop::{DesktopSettingsView, DesktopView, SettingToggleView};
pub use direct::{DirectRowView, DirectSectionView, EntryClosedView};
pub use draft_files::DraftFileView;
/// Pinned and right column (F183, F217 to F219).
pub use excerpt::{ExcerptLook, ExcerptPart};
pub use friends::{FriendView, FriendVoiceView, FriendsServerView, FriendsView};
/// GIF library (F250 to F252).
pub use gif_types::{
    AdminGifsView, GifCellView, GifListBody, GifListFooter, GifListView, GifPickerView, GifTabView,
};
pub use groups::{
    GroupActionsView, GroupNameView, LeaveGroupView, MemberPickerView, PickRowView,
    RemoveParticipantView,
};
pub use home_types::{
    BusyHomeView, CalmHomeView, CardVoiceView, FigureView, HomeCardView, HomeFigure, HomePage,
    HomeView, LiveRoomView, MentionEntryView, MentionMessageView, ServerChipView,
};
pub use image_viewer::{ImageViewerView, ViewerFileView, WholeView};
/// Launcher (F448 to F455).
pub use launcher_types::{
    LauncherBodyView, LauncherButtonView, LauncherPreviewView, LauncherSettingsView,
    LauncherSoundView, LauncherTabView, LauncherView, SourceTileView,
};
pub use library::{FolderView, LibraryCard, LibraryView, RenamingView};
pub use link_preview::{
    CardThumbnailView, LinkPreviewView, PreviewCardView, PreviewImageView, PreviewRemoveView,
};
pub use link_warning::LinkWarningView;
pub use modal_types::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
};
pub use moderation::{ModerationAction, ModerationView};
/// Videos watched in the call view (F461, F462).
pub use mosaic::{MosaicView, TileStage, TileView, VideoButton, VideoButtonView};
pub use navigation::{CallBarView, NavTab, TitleBarView};
pub use notifications::{LevelMenuView, LevelOption, NotificationsView};
pub use panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView, PushToTalkView,
    SettingsView, SliderView, TokenView,
};
pub use pins::{MessagePinView, PinItemView, PinsBody, PinsView};
pub use presence::{StatusChoiceView, StatusMenuView};
pub use preview_settings::{AdminPreviewsView, DomainListView, DomainRowView, PreviewSettingsView};
pub use priority_settings::AttenuationView;
pub use reactions::{
    ActionView, CategoryTabView, ChipView, EmojiCellView, EmojiPickerView, GridKey, PickerContent,
    ReactionsView, TipView,
};
pub use replies::{QuoteView, ReplyBandView};
pub use rich::{Emphasis, Look, NumberedLine, RichBlock, RichLine, RichText, Run};
/// Search (F220 to F224).
pub use search::{
    SearchBarView, SearchBody, SearchFailureView, SearchItemView, SearchMore, SearchScopeView,
    SearchView,
};
pub use select::{OpenSelectView, SelectOptionView, SelectView};
pub use server_photo::ServerPhotoView;
pub use server_types::{
    CenterView, ChannelGroup, ChannelItem, ChannelKindView, ChatCall, ChatKindView,
    ConnectionBadge, ServerItem, ServerMenuItem, ServerView,
};
pub use settings_cues::{CueCategoryView, CueRowView};
pub use share_types::{
    SendingView, ShareButtonView, ShareItemView, ShareMenuRow, ShareView, ViewerFeed,
    ViewerSoundView, ViewerView,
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
    AppView, ChatView, ComposerView, ControlsView, FieldView, HistoryView, MainView, MessageView,
    NicknameNoteView, OfflineView, ParticipantView, SuggestionView, ToolbarButtonView,
    VoiceBarView, VoiceLinkView,
};
pub use unheard::{UnheardSettingsView, UnheardView};
pub use voice_types::{CallStatus, IconTone, ParticipantIcon, SpeakingView, StatusTone, VoiceIcon};
pub use webcam::{CameraPreviewView, WebcamSendingView, WebcamView};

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
        // The images hide under what the root paints on top, deduced from
        // the view itself.
        let launcher = launcher::view(self, states);
        let covered = covers(modal.as_ref(), launcher.as_ref());
        let own = own_share::view(self, states);
        let in_call = mosaic::in_call(self, (&share.viewers, own.as_ref()), covered);
        let main = self.main_view(states, in_call.as_ref());
        let (focus, focus_revision) = self.focus_target(modal.as_ref(), &main);
        let title_bar = navigation::title_bar(self, &main);
        AppView {
            servers: server_items::items(self, states),
            me: title_bar.tab().and_then(|_| home::my_monogram(self)),
            me_photo: title_bar.tab().and_then(|_| home::my_photo(self, states)),
            my_status: self.status_now(states),
            title_bar,
            focus,
            focus_revision,
            focus_arrival: self.focus_arrival(focus, focus_revision),
            open_select: self.select.number(),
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
            launcher,
            webcam: webcam::view(self),
            lang: self.lang(),
            appearance: self.appearance(),
            photos: self.photo_bytes(),
            desktop: desktop::view(self),
        }
    }

    fn main_view(&self, states: &dyn ServerStates, in_call: Option<&mosaic::InCall>) -> MainView {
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
/// blocking window or panel ([`ModalView`]), launcher
/// ([`LauncherView`])? A single rule, for the root
/// ([`AppView::covered`]) and for the share's image, which would go in front
/// (F185).
fn covers(modal: Option<&ModalView>, launcher: Option<&LauncherView>) -> bool {
    modal.is_some() || launcher.is_some()
}

impl AppView {
    /// The videos watched in the call view on screen (F185, F461). Outside
    /// the call view, none: they continue without their image.
    pub fn mosaic(&self) -> Option<&MosaicView> {
        let MainView::Server(server) = &self.main else {
            return None;
        };
        match &server.center {
            CenterView::Call(call) => call.mosaic.as_ref(),
            CenterView::Chat(_) | CenterView::NoChannel => None,
        }
    }

    /// The tiles to paint: none under what covers the main window, the
    /// pictures would go in front of it (F467).
    pub fn tiles_on_screen(&self) -> Vec<TileView> {
        let tiles = self
            .mosaic()
            .map(|mosaic| mosaic.tiles.iter().chain(&mosaic.mine));
        let tiles = tiles.into_iter().flatten();
        let tiles = tiles.filter(|tile| tile.stage != TileStage::Covered);
        tiles.cloned().collect()
    }

    /// Something is painted over the main window: blocking window,
    /// panel, launcher or image viewer. The images are then removed
    /// from the call view (F185, F467).
    pub fn covered(&self) -> bool {
        covers(self.modal.as_ref(), self.launcher.as_ref()) || self.image_viewer().is_some()
    }

    /// Do ← and → go to the image viewer (F242)? Not while a window or
    /// the launcher is drawn over it: they take the keys first.
    pub fn viewer_takes_keys(&self) -> bool {
        self.image_viewer().is_some() && !covers(self.modal.as_ref(), self.launcher.as_ref())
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
}

impl AppModel {
    /// Field to activate and number of its last Tab move: field
    /// of the displayed form (F71), otherwise the search of the open emoji
    /// picker (F203), otherwise the composer if one can
    /// write.
    fn focus_target(&self, modal: Option<&ModalView>, main: &MainView) -> (Option<Field>, u64) {
        // Drawn over everything, without a field: what is typed must not go to
        // a hidden one.
        if self.launcher.is_some() {
            return (None, 0);
        }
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
