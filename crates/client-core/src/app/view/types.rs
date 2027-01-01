//! What the interface displays, already computed: formatted texts, counters,
//! rights. The interface only has to draw these values.

use std::sync::Arc;

use disvoice_protocol::{ChannelId, UserId};
use disvoice_theme::Theme;

use super::super::composer::FormatButton;
use super::super::field_text::Rewrite;
use super::super::focus::FocusArrival;
use super::super::intent::{CardTarget, Field, Intent};
use super::super::thread::ScrollOrder;
use super::gestures::{NameView, RenameView};
use super::message::MessageView;
use super::modal_types::ModalView;
use super::pins::PinsButton;
use super::reactions::{ActionView, EmojiPickerView};
use super::server_types::{ChatCall, ChatKindView, ServerItem, ServerView};
use super::voice_types::{CallStatus, ParticipantIcon, SpeakingView, VoiceIcon};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;
use crate::i18n::{Lang, NoticeKind};
use crate::servers::ServerId;
use crate::state::MicLock;

/// Complete screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppView {
    /// Added servers, in list order (F05). No longer read by
    /// the interface, which shows [`MainView::Servers`] (F173): view kept
    /// for the model and engine tests.
    pub servers: Vec<ServerItem>,
    /// What the top row carries; it stands in for the title bar on every
    /// screen (F228): tabs outside a server (F164, F165), search bar in an
    /// open server (F220).
    pub title_bar: super::TitleBarView,
    /// My avatar on the right of the top row (R2), without action: the
    /// initials and tint of the greeting nickname (F167). Absent without a
    /// server or outside the tabs.
    pub me: Option<Monogram>,
    /// My picture on that server, once in memory (F300).
    pub me_photo: Option<PhotoKey>,
    /// My status of the moment (F285), the badge of that avatar.
    pub my_status: disvoice_protocol::Status,
    /// Main part: home, "Your servers", or channels and chat of the
    /// displayed server.
    pub main: MainView,
    /// The field of the name changed in place, wherever it is drawn (F568).
    pub renaming: Option<RenameView>,
    /// Something waits for its second press: Escape puts it back to normal
    /// before anything else (F569).
    pub confirming: bool,
    /// Blocking window open on top.
    pub modal: Option<ModalView>,
    /// Information banner (F559).
    pub notice: Option<NoticeView>,
    /// Neutral lines, one per server: "Your nickname on {server} is now
    /// {nickname}." (F283).
    pub nickname_notes: Vec<NicknameNoteView>,
    /// Field that must have focus: the one Tab led to, otherwise the
    /// opening field of the window, otherwise the composer.
    pub focus: Option<Field>,
    /// Number of the last Tab move (F71): the interface gives
    /// focus when `focus` or this number changes, even towards the same field.
    pub focus_revision: u64,
    /// How the focus reached `focus`: by Tab, the interface selects the
    /// field's value (F276).
    pub focus_arrival: FocusArrival,
    /// Number of the opening of the open dropdown (F484): while there is one,
    /// its list has the keyboard, not `focus`.
    pub open_select: Option<u64>,
    /// Active voice channel, across all servers (F07).
    pub voice: Option<VoiceBarView>,
    /// Call bar at the bottom of the screen, as long as one is in voice, settings
    /// excluded (F166, F182).
    pub call: Option<super::CallBarView>,
    /// Microphone and headset buttons (F21).
    pub controls: ControlsView,
    /// Screen share outgoing and watched (F117–F125).
    pub share: super::ShareView,
    /// Launcher, over everything else (F448).
    pub launcher: Option<super::LauncherView>,
    /// One's own webcam, for the launcher and for the channel.
    pub webcam: super::WebcamView,
    /// Player of the YouTube videos; `None`, not watched here (F530).
    pub player: Option<super::PlayerStatus>,
    /// Its windows, while it is watched outside the main one (F535).
    pub player_window: Option<Box<super::PlayerWindowView>>,
    /// Displayed language (F186): the interface views ask the `i18n`
    /// module for their texts in this language.
    pub lang: Lang,
    /// Theme to apply (F161, F162, F493): the interface decides nothing.
    pub theme: Arc<Theme>,
    /// Backdrop of the window, besides the values of the theme (F498, F502).
    pub backdrop: super::BackdropView,
    /// The profile pictures in memory, by key (F300): what the screen's
    /// picture cache may decode for the avatars that name one.
    pub photos: Vec<(PhotoKey, Arc<[u8]>)>,
    /// The window's life: close button, launch, quitting (F350, F355,
    /// F356).
    pub desktop: super::DesktopView,
}

/// Voice link state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceLinkView {
    /// Connection to the channel in progress.
    Connecting,
    /// L'audio passe.
    Connected,
    /// Link lost, returning to the current channel (F08).
    Reconnecting,
    /// The voice session fails repeatedly while the server answers:
    /// audio unreachable, attempts in the background.
    Unreachable,
}

/// Active voice channel, displayed whichever server is displayed (F07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceBarView {
    /// Server of the channel.
    pub server: ServerId,
    /// Channel.
    pub channel: ChannelId,
    /// "salon / Chez nous".
    pub place: String,
    /// Link state.
    pub link: VoiceLinkView,
    /// State in full words.
    pub status: String,
}

/// Microphone and headset (F21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlsView {
    /// Microphone cut (by the headset, by an admin or where I only listen
    /// included).
    pub mic_muted: bool,
    /// Why the microphone button is inactive in the active voice: cut by an
    /// admin (F109), or I only listen (F605). Nothing goes out then.
    pub mic_lock: Option<MicLock>,
    /// Headset cut.
    pub deafened: bool,
    /// Microphone button tooltip.
    pub mic_hint: String,
    /// Headset button tooltip.
    pub deafen_hint: String,
    /// Microphone button icon (F139): crossed out as soon as the microphone is cut,
    /// by the headset or by an admin included.
    pub mic_icon: VoiceIcon,
    /// Headset button icon (F139).
    pub deafen_icon: VoiceIcon,
    /// Alert "nobody hears you" (F445), while the button blinks.
    pub unheard: Option<super::UnheardView>,
}

/// Participant of a voice channel (F12, F25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantView {
    /// User.
    pub user: UserId,
    /// Their card, opened by a click (F308).
    pub card: CardTarget,
    /// Nickname.
    pub name: String,
    /// Initials and tint of their avatar (F160), drawn from the nickname.
    pub monogram: Monogram,
    /// Their picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// Speaking right now (F25), with priority or not (F439).
    pub speaking: SpeakingView,
    /// Why they cannot speak, visible to all: microphone cut by an admin
    /// (F109), or listening only (F605).
    pub mic_lock: Option<MicLock>,
    /// The user themselves.
    pub me: bool,
    /// Displayed text: nickname, followed by "(you)" for oneself (F141: never
    /// the local volume).
    pub label: String,
    /// Microphone/headset state to the right of the name, in display order (F140).
    pub icons: Vec<ParticipantIcon>,
    /// State displayed under their name in the call view (F181).
    pub status: CallStatus,
}

/// Partie principale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainView {
    /// Home without a server: invite to add one (F150).
    Empty,
    /// Home (F150, F151, F153).
    Home(super::HomeView),
    /// "Your servers" tab: favourites, folders, "No folder" (F173).
    Servers(Box<super::LibraryView>),
    /// Server not (yet) synchronized, or stopped.
    Offline(OfflineView),
    /// Synchronized server.
    Server(Box<ServerView>),
}

/// Server without a state to display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineView {
    /// Server.
    pub server: ServerId,
    /// Name or address.
    pub title: String,
    /// State in full words.
    pub status: String,
    /// The connection is stopped and can be restarted.
    pub can_reconnect: bool,
}

/// Chat of a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatView {
    /// Channel.
    pub id: ChannelId,
    /// Channel name; that of a group has a pencil (F379).
    pub title: NameView,
    /// Text or voice channel, or direct message (F323).
    pub kind: ChatKindView,
    /// Chat of the voice room one is in, or not (R7).
    pub call: ChatCall,
    /// Historique plus ancien (F32).
    pub history: HistoryView,
    /// Newer messages, under the loaded ones (F214): `Complete` when
    /// the latest messages are loaded.
    pub newer: HistoryView,
    /// Loaded messages, from oldest to most recent; shared, so
    /// that the interface's virtualized list reads them without copying.
    pub messages: Arc<[MessageView]>,
    /// "Back to the latest messages" displayed: the thread is not at the bottom
    /// of the latest messages (F214).
    pub back_to_latest: bool,
    /// Last scroll requested, applied once per number (F214).
    pub scroll: Option<ScrollOrder>,
    /// Header button of the pinned list, shown only when a message is
    /// pinned here (F218).
    pub pins: PinsButton,
    /// Composer.
    pub composer: ComposerView,
    /// What replaces the composer where I may not write: a channel (F605), my
    /// private messages as a visitor (F603), a direct message with a member I
    /// blocked, or who is banned (F332, F336).
    pub closed: Option<super::EntryClosedView>,
    /// Emoji picker open (F203, F206).
    pub picker: Option<EmojiPickerView>,
    /// The image viewer, open on an image of the thread (F242).
    pub viewer: Option<super::ImageViewerView>,
    /// Discreet lines of a group before its loaded messages (F320).
    pub notices: Vec<String>,
    /// « {pseudo} écrit… » under the thread of a conversation (F327).
    pub typing: Option<String>,
    /// What the header of a displayed group offers (F379); `None` for a
    /// channel and a direct message.
    pub group: Option<super::GroupActionsView>,
}

/// History above the loaded messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryView {
    /// Page being loaded.
    Loading,
    /// Des messages plus anciens existent.
    More,
    /// Start of the channel reached.
    Complete,
}

/// Nickname (F113), emoji (F204) or command (F529) proposed above the
/// composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionView {
    /// "@nickname", "!command".
    pub label: String,
    /// What a command does, beside it.
    pub help: Option<String>,
    /// Chosen with the arrows: Enter or Tab confirms it.
    pub selected: bool,
    /// Click action.
    pub intent: Intent,
}

/// Text of a field and revision of its last rewrite by the model:
/// the interface takes this text back when the revision exceeds the one it has
/// already applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldView {
    /// Text.
    pub text: String,
    /// Revision.
    pub revision: u64,
    /// Cursor position to restore with the text, in bytes; `None`: at the
    /// end of the text.
    pub cursor: Option<usize>,
    /// Other end of the selection to restore with the text, in bytes
    /// (after a formatting button, F195); `None`: plain cursor.
    pub anchor: Option<usize>,
    /// Whether this rewrite starts the undo history afresh or is one undo
    /// step (F225).
    pub rewrite: Rewrite,
}

/// Composer toolbar button (F195).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarButtonView {
    /// Button: the interface sends it with the draft's selection.
    pub button: FormatButton,
    /// Button name, as a tooltip.
    pub label: String,
}

/// Composer (F30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerView {
    /// Brouillon.
    pub draft: FieldView,
    /// Prompt text.
    pub placeholder: String,
    /// Characters used out of 2,000.
    pub counter: String,
    /// Limit exceeded.
    pub over_limit: bool,
    /// Edit of a message in progress.
    pub editing: bool,
    /// "Reply to {nickname}" band, if the draft replies to a message;
    /// hidden during an edit (F211).
    pub reply: Option<super::ReplyBandView>,
    /// Validation error.
    pub error: Option<String>,
    /// Writing possible (server connected).
    pub enabled: bool,
    /// Nicknames proposed after `@` (F113); empty if the list is closed.
    /// Open, the interface passes on the up and down arrows.
    pub suggestions: Vec<SuggestionView>,
    /// Title searched for, its results, or launch on its way (F517, F519).
    pub lookup: Option<super::LookupView>,
    /// Toolbar above the input (F195), while writing
    /// as while editing a message; empty in a channel
    /// without formatting (F200) or offline.
    pub toolbar: Vec<ToolbarButtonView>,
    /// Emoji button (F203), formatting or not; absent offline.
    pub emoji: Option<ActionView>,
    /// "Attach", files of the draft, sends in progress, files of the
    /// message being edited (F235 to F238).
    pub files: super::ComposerFilesView,
}

impl ComposerView {
    /// Do the up and down arrows go to a list over the field, rather than to
    /// its cursor?
    pub fn arrows_choose(&self) -> bool {
        let results = self.lookup.as_ref().is_some_and(|list| list.takes_keys);
        !self.suggestions.is_empty() || results
    }
}

/// Information banner: one line, which leaves by itself or not (F559).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeView {
    /// Its color and its icon.
    pub kind: NoticeKind,
    /// What it says.
    pub text: String,
    /// "Close".
    pub dismiss: Intent,
}

/// Neutral line: my nickname changed while I was offline (F283).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicknameNoteView {
    /// "Your nickname on {server} is now {nickname}."
    pub text: String,
    /// Close link: `ProfileIntent::DismissNicknameNote`.
    pub dismiss: Intent,
}
