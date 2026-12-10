//! Application cliente sans interface : modèle d'écran pur (serveurs,
//! canaux, chat, formulaires, alertes, vocal, réglages audio, identité,
//! administration, partage d'écran), projection en [`AppView`] et moteur
//! qui le relie au gestionnaire de serveurs, à la chaîne audio et à la
//! chaîne de partage d'écran.
//!
//! Une interface graphique se contente de dessiner les [`AppView`] publiés
//! par [`AppHandle::views`] et de transmettre les actions de l'utilisateur
//! par [`AppHandle::send`]. Toute décision d'écran se prend ici.

mod about;
mod audio_prefs;
mod backdrop;
mod command;
mod composer;
mod debug_export;
mod describe;
mod dismiss;
mod emoji;
mod field_text;
mod focus;
mod form;
pub(crate) mod home;
mod intent;
mod interface_prefs;
mod library;
mod log_view;
mod modal;
mod model;
mod monogram;
mod panels;
mod reactions;
mod runtime;
mod sliders;
mod states;
mod text_field;
mod thread;
mod time;
mod view;
mod viewer_window;
mod voice_volume;

pub use about::{AboutInfo, BuildInfo, SystemInfo};
pub(crate) use audio_prefs::AudioPrefsError;
pub use audio_prefs::Disclosure;
/// Fond de la fenêtre (F157), calculé sans interface.
pub use backdrop::{
    BLOB_STEP, BlobImage, BlobRect, GrainTile, TILE, TileSpan, base_color, blob_images, grain_tile,
    tile_spans,
};
/// Boutons de la barre d'outils de la zone d'écriture (F195).
pub use composer::{COMPOSER_LINES, FormatButton};
/// Emojis et réactions (F203 à F210).
pub use disvoice_protocol::Emoji;
/// Identifiants et valeurs du protocole présents dans les écrans.
pub use disvoice_protocol::{
    CategoryId, ChannelAudience, ChannelId, HistoryMode, MessageId, Role, UserId,
};
/// Droit de partager l'écran d'un canal (F119) et coupure par un admin
/// (F108), présents dans les actions.
pub use disvoice_protocol::{ServerMute, SharePolicy};
pub use emoji::EmojiCategory;
pub use field_text::Rewrite;
/// Actions of a message: hover bar and menu (F226, F227).
pub use intent::MessageMenuIntent;
/// Messages épinglés (F217, F218).
pub use intent::PinIntent;
/// Réponses (F211 à F216).
pub use intent::ReplyIntent;
pub use intent::{
    AdminIntent, AdminTab, AdminTarget, BanChoice, Field, Intent, KeyPress, LogLevelFilter,
    Moderation, ModifierKey, Modifiers, SettingsTab, ShareIntent, ShortcutAction, ShortcutLine,
    Slider, Step, TrackPoint,
};
/// Rangement de « Vos serveurs » (F173 à F179).
pub use intent::{DropTarget, LibraryIntent};
pub use intent::{HoverSpot, PointerMove, ReactIntent};
/// Recherche (F220, F222).
pub use intent::{SearchIntent, SearchScopeChoice};
pub(crate) use interface_prefs::InterfacePrefsError;
pub use interface_prefs::{Appearance, ThemeChoice};
pub(crate) use library::LibraryError;
pub use library::{FolderId, Section, SortMode};
pub use log_view::{LogLevel, LogLine};
pub use model::share_viewer::{ViewerOrigin, ViewerPlace};
pub use monogram::{Monogram, Tint};
pub use runtime::{
    AppConfig, AppHandle, Closing, LaunchError, ShareBackend, VideoFeed, launch, launch_with_input,
};
pub use text_field::{Motion, TextField};
/// Fil du chat : en bas ou non, défilement demandé (F214).
pub use thread::{Reading, ScrollOrder, ScrollReport, ScrollTo};
pub use time::TimeZoneChoice;
pub use view::{
    AboutView, AddServerView, AdminCategoryView, AdminChannelView, AdminMemberView, AdminView,
    AppView, AppearanceOption, AppearanceView, AudioView, BanOption, BanView, CallBarView,
    CallShareView, CallStatus, CallView, CenterView, ChannelGroup, ChannelItem, ChannelKindView,
    ChannelSettingView, ChatCall, ChatView, ComposerView, ConnectionBadge, ControlsView,
    DeviceOption, DevicesView, ExportStatus, ExportView, FieldView, FingerprintView, HistoryView,
    HomeCardView, HomeView, IconTone, IdentityView, LevelView, LogsView, MainView, MemberView,
    MembersView, MessageView, MicTestView, ModalView, ModerationAction, ModerationView, NavTab,
    OfflineView, ParentOption, ParticipantIcon, ParticipantView, PasswordView, PickerStageView,
    PickerView, PushToTalkView, RemoveServerView, RoleChange, SendingView, ServerItem,
    ServerMenuItem, ServerView, SettingsView, ShareButtonView, ShareItemView, ShareStage,
    ShareView, ShortcutRowView, ShortcutsView, SliderView, SourceItemView, StatusTone,
    SuggestionView, TitleBarView, TokenView, ToolbarButtonView, UserCardView, ViewerView,
    VoiceBarView, VoiceIcon, VoiceLinkView,
};
pub use view::{ActionEffect, MessageAction, MessageActionView};
pub use view::{
    ActionView, CategoryTabView, ChipView, EmojiCellView, EmojiPickerView, GridKey, PickerContent,
    ReactionsView, TipView,
};
/// Accueil (F167 à F171).
pub use view::{
    BusyHomeView, CalmHomeView, CardVoiceView, FigureView, HomeFigure, HomePage, LiveRoomView,
    MentionEntryView, MentionMessageView, ServerChipView,
};
/// Texte d'un message mis en forme (F190 à F202).
pub use view::{Emphasis, Look, NumberedLine, RichBlock, RichLine, RichText, Run};
/// Épinglés et colonne de droite (F183, F217 à F219).
pub use view::{
    ExcerptLook, ExcerptPart, MessagePinView, PinItemView, PinsBody, PinsView, SideView,
};
pub use view::{FolderView, LibraryCard, LibraryView, RenamingView};
pub use view::{QuoteView, ReplyBandView, ReplyNoticeView};
/// Recherche (F220 à F224).
pub use view::{
    SearchBarView, SearchBody, SearchFailureView, SearchItemView, SearchMore, SearchScopeView,
    SearchView,
};
pub use viewer_window::{Screen, ScreenRect, WindowPlacement, viewer_window_placement};
