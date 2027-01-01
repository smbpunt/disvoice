//! Client application without interface: pure screen model (servers,
//! channels, chat, forms, alerts, voice, audio settings, identity,
//! administration, screen share), projection into [`AppView`] and engine
//! that links it to the server manager, the audio chain and the
//! screen share chain.
//!
//! A graphical interface merely draws the [`AppView`]s published
//! by [`AppHandle::views`] and passes on the user's actions
//! through [`AppHandle::send`]. Every screen decision is taken here.

mod about;
mod arming;
mod audio_prefs;
mod backdrop;
mod buttons_fit;
mod caret_blink;
mod clock;
mod command;
mod composer;
mod debug_export;
mod describe;
mod desktop;
mod dismiss;
mod emoji;
mod field_text;
mod focus;
mod form;
pub(crate) mod home;
mod inline_edit;
mod intent;
mod interface_prefs;
mod last_seen;
mod library;
mod log_view;
mod member_lists;
mod modal;
mod model;
mod monogram;
mod notice;
mod outside;
mod overlay;
mod palette;
mod panels;
mod playback;
mod reactions;
mod runtime;
mod selection;
mod server_photos;
mod sliders;
mod states;
mod storage_alert;
mod text_field;
mod themes;
mod thread;
mod time;
mod title_scroll;
mod video_plan;
mod video_prefs;
mod view;
mod viewer_frame;
mod viewer_window;
mod voice_volume;
mod window_follow;

/// The desktop system, for the rules that differ (F268, F269).
pub use crate::desktop::DesktopSystem;
/// Pictures decoded for the screen, as logic: a still frame, a GIF one
/// frame at a time, the box of a thumbnail, what a picture cache keeps.
pub use crate::files::display::{
    DisplayError, GifFrames, GifStream, Offered, PictureUse, Playback, Retention, THUMBNAIL_BOX,
    decode_photo, decode_still, frame_delay, photo_side, thumbnail_box,
};
/// A picture of the thread: an attached image or a picture of a link
/// preview (F240, F386).
pub use crate::files::picture_id::PictureId;
/// A video, share or webcam, that the actions name (F461).
pub use crate::media::VideoId;
/// Notification level of a server or a place (F342).
pub use crate::notify::Level as NotifyLevel;
pub use about::{AboutInfo, BuildInfo, SystemInfo};
/// What asks for two presses, and the names a pencil changes (F568, F569).
pub use arming::{ArmTarget, CardLoss};
pub use audio_prefs::Disclosure;
pub(crate) use audio_prefs::{AudioPrefsError, lenient};
/// Window background (F157), computed without an interface.
pub use backdrop::{
    BLOB_STEP, BackdropDrift, BackdropPicture, BackdropScene, BlobImage, BlobRect, BlobShift,
    GrainTile, Shelf, TILE, TileSpan, VignetteImage, blob_images, cover, frame_tones, grain_tile,
    stroke_width, strokes, tile_spans, vignette_image,
};
/// Buttons reduced to their icon when room is short (F263).
pub use buttons_fit::ButtonsFit;
/// Blinking of the caret of a text field (F275).
pub use caret_blink::{CaretBlink, CaretFrame, CaretScene};
/// Commands written in the chat (F514, F529).
pub use composer::command::{CommandFault, CommandWord};
/// Toolbar buttons of the writing area (F195).
pub use composer::{COMPOSER_LINES, FormatButton};
/// The close button and the icon's menu (F350, F352).
pub use desktop::{CloseAction, tray_intent};
/// Emojis and reactions (F203 to F210).
pub use disvoice_protocol::Emoji;
/// Site of a profile link, whose icon the member card draws (F295).
pub use disvoice_protocol::LinkSite;
/// Cut by an admin (F108), present in the actions.
pub use disvoice_protocol::ServerMute;
/// Protocol identifiers and values present in the screens.
pub use disvoice_protocol::{
    CategoryId, ChannelId, FileId, HistoryMode, MessageId, PlaybackEntryId, PublicKey, RightState,
    RoleId, ServerRight, SettingKey, SettingsScope, Status, UserId,
};
/// GIF of the library, by its opaque identifier (F250, F254), and the
/// state of the library (F252).
pub use disvoice_protocol::{GifId, GifLibraryState};
/// Link of my profile, which its trash names (F569).
pub use disvoice_protocol::{LinkHandle, ProfileLink};
pub use emoji::EmojiCategory;
pub use field_text::Rewrite;
/// How the focus reached a field (F276).
pub use focus::FocusArrival;
/// Pencil and two presses (F568 to F570).
pub use inline_edit::EditTarget;
/// "Amis en ligne" of the home (F375).
pub use intent::FriendsIntent;
pub use intent::GestureIntent;
/// GIF library (F250 to F252).
pub use intent::GifIntent;
/// Actions of a message: hover bar and menu (F226, F227).
pub use intent::MessageMenuIntent;
/// Card of the music of a voice channel (F527).
pub use intent::MusicCardIntent;
/// Pinned messages (F217, F218).
pub use intent::PinIntent;
/// Player of the YouTube videos (F530 to F536).
pub use intent::PlaybackIntent;
/// Profile (F278 to F283).
pub use intent::ProfileIntent;
/// Replies (F211 to F216).
pub use intent::ReplyIntent;
/// Picture of the server (F361, F362).
pub use intent::ServerPhotoIntent;
/// Theme of the server, for an admin (F506).
pub use intent::ServerThemeIntent;
/// Imported themes (F503, F504).
pub use intent::ThemeIntent;
/// Actions on the videos one watches (F461 to F468).
pub use intent::VideoIntent;
/// Actions on one's own webcam (F456, F476).
pub use intent::WebcamIntent;
pub use intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminRoleIntent, AdminSeeAsIntent,
    AdminServerIntent, AdminTab, AdminTarget, Arrow, BanChoice, CueIntent, DesktopIntent,
    DirectIntent, Field, Intent, KeyPress, LogLevelFilter, MemberList, Moderation, ModifierKey,
    Modifiers, ParticipantIntent, PlaceSpot, RoleSpot, SettingsPane, SettingsTab, ShareIntent,
    SharedSlider, ShortcutAction, ShortcutLine, ShownMembers, Slider, Step, TrackPoint,
    UnheardIntent,
};
/// Files attached to the draft (F234, F235).
pub use intent::{Attachable, DraftFileId, FilesIntent, PictureIntent, SendId, ViewerStep};
/// Card of a member (F306 to F311).
pub use intent::{CardAnchor, CardTarget, MemberCardIntent};
/// Storage, cleanups and alert (F255 to F260).
pub use intent::{CleanupChoice, StorageIntent};
/// Link previews (F387, F396).
pub use intent::{DomainList, LinkPreviewIntent};
/// Arrangement of "Your servers" (F173 to F179).
pub use intent::{DropTarget, LibraryIntent};
pub use intent::{HoverSpot, PointerMove, ReactIntent};
/// Launcher (F448 to F455).
pub use intent::{LauncherIntent, LauncherTab};
/// Notifications (F341 to F349).
pub use intent::{LevelTarget, NotifyIntent};
/// What plays, for everyone (F523, F528).
pub use intent::{PlaybackOrder, QueueOrder};
/// Recherche (F220, F222).
pub use intent::{SearchIntent, SearchScopeChoice};
/// Dropdown (F484).
pub use intent::{SelectId, SelectIntent, SelectOpening};
pub(crate) use interface_prefs::InterfacePrefsError;
pub use interface_prefs::{Appearance, FixedBackdrop, ThemeChoice};
pub(crate) use library::LibraryError;
pub use library::{FolderId, Section, SortMode};
pub use log_view::{LogLevel, LogLine};
/// My own share in the call view, shown or hidden (F459).
pub use model::OwnShare;
/// Place of a webcam over a share (F482).
pub use model::bubble::{BubblePlace, BubbleRoom, BubbleSizes};
/// Places of the webcams and photos in the call view (F478).
pub use model::gallery::{GallerySizes, gallery_cell};
/// Where the videos go in the call view (F459, F462).
pub use model::mosaic::{
    MosaicLayout, MosaicShape, MosaicSizes, TileRect, mosaic_layout, mosaic_tiles,
};
/// Key of a profile picture in memory, named by the avatars (F300).
pub use model::photos::PhotoKey;
pub use model::share_viewer::{ViewerMove, ViewerOrigin, ViewerPlace};
pub(crate) use model::{Addressing, MessagePlace, message_cue};
pub use monogram::{Monogram, Tint};
/// Text of the information banner, to close it (F559).
pub use notice::NoticeId;
/// Pages of the help and of the agreement of the videos (F531, F538).
pub use outside::OutsidePage;
/// Colours of the roles (F592).
pub use palette::NamedColor;
/// Place of the player of the videos (F532).
pub use playback::{
    BarShown, DropSide, Neighbours, PlaybackRefusal, PlayerFill, StageLayout, StageRoom, StageRow,
    stage_layout,
};
/// Measuring entry point of the pictures (T83).
#[cfg(feature = "measure")]
pub use runtime::measure::{MEASURED_SERVER, MeasureCase, launch_measure};
pub use runtime::{
    AppConfig, AppHandle, CameraImages, Closing, DesktopBackend, IDLE_PERIOD, LaunchError,
    ShareBackend, VideoFeed, WatchedVideo, WatchedVideos, launch, launch_with_input,
};
/// Text selected in the thread of the chat (F560).
pub use selection::{
    Pointed, Press, PressedOn, Release, SelectionUnit, ShownThread, TextPlace, ThreadSelection,
    part_starts, scroll_speed, text_at_height, without_hidden,
};
pub use text_field::{Motion, TextField};
/// No theme of Disvoice could be read at launch (F493).
pub use themes::NoTheme;
/// Imported themes (F500 to F504).
pub use themes::import::ImportRefusal;
pub(crate) use themes::library::MAX_IMPORTED;
pub use themes::library::{ImportedId, ThemeFault};
/// Chat thread: at the bottom or not, requested scroll (F214).
pub use thread::{Reading, ScrollOrder, ScrollReport, ScrollTo};
pub use time::TimeZoneChoice;
/// A long title that slides under the pointer (F567).
pub use title_scroll::{TitleFrame, TitlePlace, TitleScene, TitleScroll};
/// Size at which a video is drawn (F468).
pub use video_plan::DrawnSize;
/// Why the player of the videos is off the screen, and its room (F532, F533).
pub use video_plan::{PlayerHidden, PlayerRoom};
/// Backdrop of the window (F496 to F498, F502).
pub use view::BackdropView;
/// What becomes of the player of the videos (F530 to F536).
pub use view::PlayerStatus;
pub use view::member_card::{
    CardAdminView, CardButtonView, CardDirectView, CardEdge, CardLinkView, CardPlacement,
    CardStepView, MemberCardView,
};
/// What keeps Tab for itself (F572, F575).
pub use view::on_screen::TabGround;
/// "Profile" tab of the settings (F304).
pub use view::profile::{
    AutoAwayView, BlockedRowView, BlockedView, DelayChoiceView, DirectPartView, LinkView,
    LinksView, MyPartsView, MyProfileView, PartView, PhotoStageView, PhotoView, ProfileView,
    ReadingView, RefuseView, ServerChoiceView, SiteChoiceView, TaglineView,
};
pub use view::{
    AboutView, AddServerView, AdminCategoryView, AdminChannelView, AdminChannelsView,
    AdminGroupView, AdminMemberView, AdminMembersView, AdminServerView, AdminView, AppView,
    AppearanceOption, AppearanceView, AudioView, BanOption, BanView, BannedView, CallBarView,
    CallStatus, CallView, CenterView, ChannelGroup, ChannelItem, ChannelKindView, ChatCall,
    ChatKindView, ChatView, ComposerView, ConnectionBadge, ControlsView, DeviceOption, DevicesView,
    DirectRowView, DirectSectionView, EntryClosedView, ExportStatus, ExportView, FieldView,
    FingerprintView, GearView, HistoryView, HomeCardView, HomeView, IconTone, IdentityView,
    LevelMenuView, LevelOption, LevelView, LogsView, MainView, MemberFilterView, MemberGroupView,
    MemberMenuView, MemberSearchView, MemberView, MembersView, MessageView, MicTestView, ModalView,
    ModerationAction, ModerationView, NavTab, NicknameNoteView, NoticeView, NotificationsView,
    OfflineView, ParticipantIcon, ParticipantView, PasswordView, PushToTalkView, RemoveServerView,
    SendingView, ServerItem, ServerMenuItem, ServerPhotoView, ServerView, SettingsView,
    ShareButtonView, ShareItemView, ShareMenuRow, ShareView, ShortcutRowView, ShortcutsView,
    SliderView, SpeakingView, StatusTone, SuggestionView, TitleBarView, TokenView,
    ToolbarButtonView, ViewerFeed, ViewerSoundView, ViewerView, VoiceBarView, VoiceIcon,
    VoiceLinkView,
};
pub use view::{ActionEffect, MessageAction, MessageActionView};
pub use view::{
    ActionView, CategoryTabView, ChipView, EmojiCellView, EmojiPickerView, GridKey, PickerContent,
    ReactionsView, TipView,
};
/// GIF library (F250 to F252).
pub use view::{
    AdminGifsView, GifCellView, GifChangesView, GifListBody, GifListFooter, GifListView,
    GifPickerView, GifSearchView, GifTabView,
};
/// "Link previews" tab of the admin menu (F398 to F400).
pub use view::{AdminPreviewsView, DomainListView, DomainRowView, PreviewSettingsView};
pub use view::{
    AdminQuestionView, AllChannelsView, AllowedView, ChangedChannelView, ChangedChannelsView,
    CheckListView, CheckRowView, CheckState, FollowedSelectView, OriginView, OtherSettingsView,
    PaneTabView, PaneView, PillView, ScopeContentView, ScopeSettingsView, SeeAsView,
    SeenActionView, WhoView,
};
/// Parts of the administration page.
pub use view::{AdminRoleView, AdminRolesView, RoleHoldersView, RoleRightsView, RoleSettingsView};
/// The theme of a server, for its admins (F506).
pub use view::{AdminThemeView, ThemePreviewView};
/// Pictures of the thread and the image viewer (F240 to F242).
pub use view::{
    AttachmentsView, ImageViewerView, PictureMotion, PictureView, ThumbnailView, ViewerFileView,
    WholeView,
};
/// What a voice channel plays, its banner and its queue (F527, F528).
pub use view::{
    BarLine, PlaybackBannerView, PlaybackControlsView, PlayingKind, PlayingView, QueueButtonView,
    QueueButtonsView, QueueId, QueueItemView, QueueView, SharedSliderView, SpeedView, TimeView,
    VideoBar, queue_drop_side,
};
/// Webcam over the share of the same person (F482), and in the channel list
/// (F477).
pub use view::{BubbleView, WebcamItemView};
/// Home (F167 to F171).
pub use view::{
    BusyHomeView, CalmHomeView, CardVoiceView, FigureView, HomeFigure, HomePage, LiveRoomView,
    MentionEntryView, MentionMessageView, ServerChipView,
};
/// One's own webcam (F471).
pub use view::{CameraPreviewView, WebcamSendingView, WebcamView};
/// Link previews and the warning before opening a link (F384 to F387).
pub use view::{
    CardThumbnailView, LinkPreviewView, LinkWarningView, PreviewCardView, PreviewImageView,
};
pub use view::{
    CheckboxView, ComposerFilesView, DownloadFolderView, DownloadStage, DownloadView,
    DraftFileView, EditFileView, MessageFileView, OutgoingFileView, OutgoingView,
};
/// Pencil and two presses (F568 to F570).
pub use view::{ConfirmView, NameFieldView, NameView, PencilView, RenameView};
/// Interface sounds of the settings (F357 to F359).
pub use view::{CueCategoryView, CueRowView};
/// The window's life and its settings (F350, F355, F356).
pub use view::{DesktopSettingsView, DesktopView, SettingToggleView};
/// Message text formatted (F190 to F202).
pub use view::{Emphasis, Look, NumberedLine, RichBlock, RichLine, RichText, Run};
/// Pinned and right column (F183, F217 to F219).
pub use view::{
    ExcerptLook, ExcerptPart, MessagePinView, PinItemView, PinsBody, PinsButton, PinsView, SideView,
};
/// The music of a voice channel and its card (F527).
pub use view::{FloatingMusicView, MusicCardView, MusicControlsView, MusicToggleView, MusicView};
pub use view::{FolderView, LibraryCard, LibraryView};
/// "Amis en ligne" of the home (F372 to F375).
pub use view::{FriendView, FriendVoiceView, FriendsServerView, FriendsView};
/// Groups and the member picker (F318 to F321).
pub use view::{GroupActionsView, LeaveGroupView, MemberPickerView, PickRowView};
/// Imported themes (F500 to F504).
pub use view::{
    ImportedThemeView, ThemeNoticeAccept, ThemeNoticeLine, ThemeNoticeTone, ThemeNoticeView,
    ThemeWarningView, ThemeWorkView,
};
pub use view::{
    LauncherBodyView, LauncherButtonView, LauncherPreviewView, LauncherSettingsView,
    LauncherSoundView, LauncherTabView, LauncherView, SourceTileView,
};
/// Limits of the videos in the admin menu (F475).
pub use view::{LimitGroupView, VideoLimitsView};
/// Results of a title (F517), loss of the music (F549), music program for the
/// admins (F546).
pub use view::{LookupView, MusicLostView, MusicProgramView, ResultView};
/// Videos watched in the call view (F461, F462).
pub use view::{MosaicView, TileStage, TileView, VideoButton, VideoButtonView};
/// Note of a playback in the chat (F539), and "Watch together" on a preview
/// (F518).
pub use view::{NoteView, SeeVideoView, WatchTogetherView};
/// Dropdown (F484).
pub use view::{OpenSelectView, SelectOptionView, SelectView};
/// Watching the video of a voice channel (F530 to F538).
pub use view::{
    PageLinkView, PlayerWindowView, VideoReminderView, WatchActionView, WatchAgreementView,
    WatchMoveView, WatchSettingsView, WatchView,
};
pub use view::{QuoteView, ReplyBandView};
pub use view::{
    RemovalView, StorageAlertView, StorageChannelView, StorageFiguresView, StorageLimitsView,
    StorageLineView, StorageView, StoredFileView, TotalQuotaView,
};
/// Search (F220 to F224).
pub use view::{
    SearchBarView, SearchBody, SearchFailureView, SearchItemView, SearchMore, SearchScopeView,
    SearchView,
};
/// Webcams at the place of the photos (F478, F481).
pub use view::{SeatFace, SeatNoteView, SeatView, WebcamsButtonView, WebcamsView};
/// My status menu (F284).
pub use view::{StatusChoiceView, StatusMenuView};
/// Closed microphone alert (F445, F446).
pub use view::{UnheardSettingsView, UnheardView};
/// Where the image viewer puts its bar and image (F268).
pub use viewer_frame::{PictureFrame, ViewerInsets, viewer_insets};
pub use viewer_window::{Screen, ScreenRect, WindowPlacement, viewer_window_placement};
/// The windows of the videos, followed as the system shows them (F465, F467).
pub use window_follow::{WindowOf, WindowReports};
