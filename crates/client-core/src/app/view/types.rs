//! What the interface displays, already computed: formatted texts, counters,
//! rights. The interface only has to draw these values.

use std::sync::Arc;

use disvoice_protocol::{ChannelId, MessageId, UserId};
use disvoice_theme::Theme;

use super::super::composer::FormatButton;
use super::super::field_text::Rewrite;
use super::super::focus::FocusArrival;
use super::super::intent::{CardTarget, Field, Intent};
use super::super::thread::ScrollOrder;
use super::modal_types::ModalView;
use super::reactions::{ActionView, EmojiPickerView, ReactionsView};
use super::rich::RichText;
use super::server_types::{ChatCall, ChatKindView, ServerItem, ServerView};
use super::voice_types::{CallStatus, ParticipantIcon, SpeakingView, VoiceIcon};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;
use crate::i18n::Lang;
use crate::servers::ServerId;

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
    /// Blocking window open on top.
    pub modal: Option<ModalView>,
    /// Information banner (send failure…).
    pub notice: Option<String>,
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
    /// Microphone cut (by the headset or by an admin included).
    pub mic_muted: bool,
    /// Microphone cut by an admin in the active voice (F109): nothing goes out,
    /// whichever the button.
    pub server_muted: bool,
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
    /// Microphone cut by an admin (F109), visible to all.
    pub server_muted: bool,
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
    /// Channel name.
    pub title: String,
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
    /// The pinned list is open in the right column: the
    /// header button closes it (F218).
    pub pins_open: bool,
    /// Composer.
    pub composer: ComposerView,
    /// What replaces the composer of a direct message with a member I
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

/// Message (F31, F33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    /// Message.
    pub id: MessageId,
    /// Nickname of the author.
    pub author: String,
    /// Initials of the author, beside the message (F300).
    pub author_monogram: Monogram,
    /// Picture of the author, once in memory (F300).
    pub author_photo: Option<PhotoKey>,
    /// Card of the author, opened by their avatar or nickname (F308).
    pub author_card: CardTarget,
    /// Date and time sent.
    pub time: String,
    /// Displayed text: as written, each mention span with the current
    /// nickname (F281); what "Copy text" copies.
    pub body: String,
    /// The same text ready to draw (F190 to F202): formatted, or raw
    /// if the channel has no formatting (F200), with its links, its
    /// hidden or revealed spoilers and its mentions outside code (F112,
    /// F198).
    pub text: RichText,
    /// The message mentions me, or replies to one of my messages if the box
    /// of F216 is ticked: it is highlighted (F115, F215).
    pub mentions_me: bool,
    /// Line of the quoted message, if the message is a reply (F212, F213).
    pub quote: Option<super::QuoteView>,
    /// Shows "edited".
    pub edited: bool,
    /// Message of the user.
    pub own: bool,
    /// Actions of the hover bar, before "…": the permitted actions that
    /// have a place in the bar, in menu order (F226). "Reply" stays
    /// during the editing of a message, where it does nothing: hiding it
    /// would change every message of the thread at once.
    pub bar: Vec<super::MessageActionView>,
    /// Every permitted action, in menu order, while the menu of this
    /// message is open (F226, F227); `None` otherwise.
    pub menu: Option<Vec<super::MessageActionView>>,
    /// Being edited in the composer.
    pub editing: bool,
    /// Message targeted by the last jump, highlighted (F214).
    pub focused: bool,
    /// Pills (F206 to F210).
    pub reactions: ReactionsView,
    /// Pin mark and lines (F217, F219).
    pub pin: super::MessagePinView,
    /// Its images and other files (F240 to F243).
    pub attachments: super::AttachmentsView,
    /// Preview of its first link, if it shows (F384 to F386, F393).
    pub link_preview: Option<super::LinkPreviewView>,
    /// « Vu » or « Vu par … » under the last of my messages another read
    /// (F328).
    pub seen: Option<String>,
    /// Discreet lines of a group under this message, never kept in the
    /// history (F320).
    pub notices: Vec<String>,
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

/// Neutral line: my nickname changed while I was offline (F283).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicknameNoteView {
    /// "Your nickname on {server} is now {nickname}."
    pub text: String,
    /// Close link: `ProfileIntent::DismissNicknameNote`.
    pub dismiss: Intent,
}
