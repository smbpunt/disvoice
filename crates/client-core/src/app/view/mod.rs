//! Projection of the model into a screen: what the interface draws, computed
//! from the model and the servers' state.

mod about;
mod actions;
pub(crate) mod admin;
mod admin_theme;
mod admin_types;
mod appearance;
mod attachments;
mod backdrop;
mod banner;
mod bubble;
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
mod gestures;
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
mod lookup;
mod marks;
pub(crate) mod member_card;
mod mentions;
mod message;
mod modal;
mod modal_types;
mod moderation;
mod mosaic;
mod music_card;
mod navigation;
mod note;
pub(crate) mod notification;
mod notifications;
pub(super) mod on_screen;
mod own_share;
mod panel_types;
mod panels;
mod pins;
mod playback;
mod playback_admin;
mod player_window;
mod presence;
mod preview_settings;
mod priority_settings;
pub(crate) mod profile;
mod queue;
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
mod theme_notice;
mod themes;
mod transfers;
mod types;
mod unheard;
mod video_admin;
mod video_bar;
mod voice;
mod voice_types;
mod watch;
mod webcam;
mod webcam_items;
mod webcam_seats;

pub use about::{AboutView, ExportStatus, ExportView, LogsView};
pub use actions::{ActionEffect, MessageAction, MessageActionView};
#[cfg(test)]
pub(crate) use admin::FlatSettings;
pub use admin::{
    AdminCategoryView, AdminChannelView, AdminChannelsView, AdminGroupView, AdminMemberView,
    AdminMembersView, AdminQuestionView, AdminRoleView, AdminRolesView, AdminServerView,
    AllChannelsView, AllowedView, BanOption, BanView, BannedView, ChangedChannelView,
    ChangedChannelsView, CheckListView, CheckRowView, CheckState, FollowedSelectView, GearView,
    MemberFilterView, MemberGroupView, MemberSearchView, OriginView, OtherSettingsView,
    PaneTabView, PaneView, PillView, RoleHoldersView, RoleRightsView, RoleSettingsView,
    ScopeContentView, ScopeSettingsView, SeeAsView, SeenActionView, WhoView,
};
/// The theme of a server, for its admins (F506).
pub use admin_theme::{AdminThemeView, ThemePreviewView};
pub use admin_types::AdminView;
pub use appearance::{AppearanceOption, AppearanceView, CheckboxView, DownloadFolderView};
pub use attachments::{AttachmentsView, Motion as PictureMotion, PictureView, ThumbnailView};
/// Backdrop of the window (F496 to F498, F502).
pub use backdrop::BackdropView;
/// What a voice channel plays (F527, F528).
pub use banner::{
    PlaybackBannerView, PlaybackControlsView, PlayingKind, PlayingView, SharedSliderView,
    SpeedView, TimeView,
};
/// Webcam over the share of the same person (F482).
pub use bubble::BubbleView;
pub use call_types::{CallView, MemberMenuView, MemberView, MembersView};
pub use desktop::{DesktopSettingsView, DesktopView, SettingToggleView};
pub use direct::{DirectRowView, DirectSectionView, EntryClosedView};
pub use draft_files::DraftFileView;
/// Pinned and right column (F183, F217 to F219).
pub use excerpt::{ExcerptLook, ExcerptPart};
pub use friends::{FriendView, FriendVoiceView, FriendsServerView, FriendsView};
/// Pencil and two presses (F568 to F570).
pub use gestures::{ConfirmView, NameFieldView, NameView, PencilView, RenameView};
/// GIF library (F250 to F252).
pub use gif_types::{
    AdminGifsView, GifCellView, GifChangesView, GifListBody, GifListFooter, GifListView,
    GifPickerView, GifSearchView, GifTabView,
};
pub use groups::{GroupActionsView, LeaveGroupView, MemberPickerView, PickRowView};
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
pub use library::{FolderView, LibraryCard, LibraryView};
pub use link_preview::{
    CardThumbnailView, LinkPreviewView, PreviewCardView, PreviewImageView, WatchTogetherView,
};
pub use link_warning::LinkWarningView;
pub use lookup::{LookupView, ResultView};
pub use message::MessageView;
pub use modal_types::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
};
pub use moderation::{ModerationAction, ModerationView};
/// Videos watched in the call view (F461, F462).
pub use mosaic::{MosaicView, TileStage, TileView, VideoButton, VideoButtonView};
/// The music of a voice channel and its card (F527).
pub use music_card::{
    FloatingMusicView, MusicCardView, MusicControlsView, MusicToggleView, MusicView,
};
pub use navigation::{CallBarView, NavTab, TitleBarView};
pub use note::{NoteView, SeeVideoView};
pub use notifications::{LevelMenuView, LevelOption, NotificationsView};
pub use panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView, PushToTalkView,
    SettingsView, SliderView, TokenView,
};
pub use pins::{MessagePinView, PinItemView, PinsBody, PinsButton, PinsView};
pub(super) use playback::player_in_trouble;
pub use playback::{MusicLostView, PlayerStatus};
pub use playback_admin::MusicProgramView;
/// Its windows outside the main one (F535).
pub use player_window::PlayerWindowView;
pub use presence::{StatusChoiceView, StatusMenuView};
pub use preview_settings::{AdminPreviewsView, DomainListView, DomainRowView, PreviewSettingsView};
/// The queues of a voice channel (F528).
pub use queue::{
    QueueButtonView, QueueButtonsView, QueueId, QueueItemView, QueueView, queue_drop_side,
};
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
    RemovalView, StorageAlertView, StorageChannelView, StorageFiguresView, StorageLimitsView,
    StorageLineView, StorageView, StoredFileView, TotalQuotaView,
};
/// Imported themes (F500 to F504).
pub use theme_notice::{ThemeNoticeAccept, ThemeNoticeLine, ThemeNoticeTone, ThemeNoticeView};
pub use themes::{ImportedThemeView, ThemeWarningView, ThemeWorkView};
pub use transfers::{
    ComposerFilesView, DownloadStage, DownloadView, EditFileView, MessageFileView,
    OutgoingFileView, OutgoingView,
};
pub use types::{
    AppView, ChatView, ComposerView, ControlsView, FieldView, HistoryView, MainView,
    NicknameNoteView, NoticeView, OfflineView, ParticipantView, SuggestionView, ToolbarButtonView,
    VoiceBarView, VoiceLinkView,
};
pub use unheard::{UnheardSettingsView, UnheardView};
/// Limits of the videos in the admin menu (F475).
pub use video_admin::{LimitGroupView, VideoLimitsView};
pub use video_bar::{BarLine, VideoBar};
pub use voice_types::{CallStatus, IconTone, ParticipantIcon, SpeakingView, StatusTone, VoiceIcon};
/// Watching the video of the channel (F530 to F538).
pub use watch::{
    PageLinkView, VideoReminderView, WatchActionView, WatchAgreementView, WatchMoveView,
    WatchSettingsView, WatchView,
};
pub use webcam::{CameraPreviewView, WebcamSendingView, WebcamView};
pub use webcam_items::WebcamItemView;
/// Webcams at the place of the photos (F478, F481).
pub use webcam_seats::{SeatFace, SeatNoteView, SeatView, WebcamsButtonView, WebcamsView};

use super::field_text::FieldText;
use super::focus;
use super::intent::Field;
use super::model::{AppModel, Screen};
use super::states::ServerStates;
use crate::i18n::ConnectionText;
use crate::invite::Invite;
use crate::servers::ConnectionStatus;
use on_screen::covers;

/// What the call view shows of the videos.
struct InCall<'a> {
    mosaic: Option<mosaic::InCall>,
    webcams: webcam_seats::Seated<'a>,
}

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
        let own_webcam = own_share::webcam(self, states);
        let in_call = InCall {
            mosaic: mosaic::in_call(self, (&share.viewers, own.as_ref()), covered),
            webcams: webcam_seats::Seated {
                viewers: &share.viewers,
                own: own_webcam.as_ref(),
                covered,
            },
        };
        let main = self.main_view(states, &in_call);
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
            renaming: self.rename_view(),
            confirming: self.arming_ends_in().is_some(),
            modal,
            notice: self.notice_view(),
            nickname_notes: navigation::nickname_notes(self),
            voice: voice::bar(self, states),
            call: navigation::call_bar(self, states),
            controls: voice::controls(self, states),
            share,
            launcher,
            webcam: webcam::view(self),
            player: playback::status(self, states),
            player_window: player_window::view(self, states).map(Box::new),
            lang: self.lang(),
            theme: self.theme(),
            backdrop: backdrop::view(self),
            photos: self.photo_bytes(),
            desktop: desktop::view(self),
        }
    }

    fn main_view(&self, states: &dyn ServerStates, in_call: &InCall<'_>) -> MainView {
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
