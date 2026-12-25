//! User actions, as the interface passes them to the model.

use std::ops::Range;
use std::path::PathBuf;

mod admin;
mod desktop;
mod direct;
mod field;
mod files;
mod friends;
mod gifs;
mod launcher;
mod library;
mod link_preview;
mod member_card;
mod message_menu;
mod notify;
mod pins;
mod profile;
mod react;
mod reply;
mod search;
mod select;
mod server_photo;
mod settings;
mod share;
mod storage;
mod video;
mod webcam;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use super::composer::FormatButton;
use super::interface_prefs::{Appearance, ThemeChoice};
use super::thread::ScrollReport;
use super::viewer_window::WindowPlacement;
use crate::audio::{Activation, DeviceChoice, MouseButton, NoiseReduction};
use crate::i18n::LanguageChoice;
pub use crate::input::{ModifierKey, Modifiers, ShortcutAction, ShortcutLine};
use crate::media::VideoId;
use crate::servers::ServerId;
pub use admin::{AdminIntent, AdminTab, AdminTarget, BanChoice, Moderation, VideoLimit};
pub use desktop::DesktopIntent;
pub use direct::{DirectIntent, ParticipantIntent};
pub use field::Field;
pub use files::{Attachable, DraftFileId, FilesIntent, PictureIntent, SendId, ViewerStep};
pub use friends::FriendsIntent;
pub use gifs::GifIntent;
pub use launcher::{LauncherIntent, LauncherTab};
pub use library::{DropTarget, LibraryIntent};
pub use link_preview::{DomainList, LinkPreviewIntent};
pub use member_card::{CardAnchor, CardTarget, MemberCardIntent};
pub use message_menu::MessageMenuIntent;
pub use notify::{LevelTarget, NotifyIntent};
pub use pins::PinIntent;
pub use profile::ProfileIntent;
pub use react::{HoverSpot, PointerMove, ReactIntent};
pub use reply::ReplyIntent;
pub use search::{SearchIntent, SearchScopeChoice};
pub use select::{SelectId, SelectIntent, SelectOpening};
pub use server_photo::ServerPhotoIntent;
pub use settings::{CueIntent, LogLevelFilter, SettingsTab, UnheardIntent};
pub use share::ShareIntent;
pub use storage::{CleanupChoice, StorageIntent};
pub use video::VideoIntent;
pub use webcam::WebcamIntent;

/// Slider setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slider {
    /// Voice activation threshold (F20).
    Threshold,
    /// Microphone gain (F23).
    Gain,
    /// Local volume of a user of the displayed server (F24).
    UserVolume(UserId),
    /// Volume of the interface sounds (F60).
    CueVolume,
    /// Volume of the call bar's voices, applied on top of the volume
    /// of each user (F182).
    VoiceVolume,
    /// Volume of the watched share of this person (F123, F463).
    ShareVolume(UserId),
}

/// Point of a slider bar where one clicks or drags: offset
/// from its left edge and length of the bar, in whole points. The
/// offset may go out of the bar (dragging beyond an edge); the
/// length is never zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackPoint {
    offset: i32,
    length: u32,
}

impl TrackPoint {
    /// Point at `offset` from the left edge of a bar `length` long;
    /// `None` for a bar of zero length.
    pub fn new(offset: i32, length: u32) -> Option<Self> {
        (length > 0).then_some(Self { offset, length })
    }

    /// Place on the bar, from 0 (left edge) to 1 (right edge), bounded.
    pub(crate) fn fraction(self) -> f32 {
        // Points of a window: far from the precision limits of an f64.
        let fraction = f64::from(self.offset) / f64::from(self.length);
        fraction.clamp(0.0, 1.0) as f32
    }
}

/// Direction of a step (move, bitrate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Down (lower value, or higher position in the list).
    Down,
    /// Up (higher value, or lower position in the list).
    Up,
}

/// Keyboard key pressed while typing the push-to-talk
/// key or a shortcut, as the interface receives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPress {
    /// Name of the key given by the interface ("f13", "a"...).
    pub key: String,
    /// Modificateurs tenus.
    pub modifiers: Modifiers,
}

/// User action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// The text of a field changed.
    Edit(Field, String),
    /// Enter in a field: validates the form or sends the message.
    Submit(Field),
    /// Escape: closes the open window or panel, or cancels the
    /// editing of a message. The fingerprint alert requires an
    /// explicit choice.
    Cancel,
    /// Click outside the open popup: closes it if nothing was modified in it
    /// (F68), never for the fingerprint alert (F69).
    DismissOutside,
    /// Tab in a field: moves to the next field of the form, going
    /// back to the first after the last (F71).
    FocusNext(Field),
    /// Shift+Tab in a field: goes back to the previous field (F71).
    FocusPrevious(Field),
    /// The keyboard focus left a field (Tab, a click elsewhere, the field
    /// no longer drawn): a field of the profile is saved (F376).
    FieldLeft(Field),
    /// Up arrow in a field: previous nickname of the list offered
    /// by the writing area (F113); without a list, nothing.
    ArrowUp(Field),
    /// Down arrow in a field: next nickname of the list offered
    /// (F113); without a list, nothing.
    ArrowDown(Field),
    /// Click on a nickname of the offered list, by its place (F113).
    PickSuggestion(usize),
    /// The cursor of a field is at this place, in bytes; the writing
    /// area uses it to find the mention in progress (F113).
    Caret(Field, usize),
    /// Toolbar button or shortcut of the writing area
    /// (F195, F196), with the draft selection at that moment, in bytes;
    /// no effect in a channel without formatting (F200).
    Format(FormatButton, Range<usize>),
    /// Opens the add-server form (F01).
    OpenAddServer,
    /// Validates the add-server form.
    ConfirmAddServer,
    /// Invitation link clicked, passed as is by the system (F105):
    /// the model parses it, and nothing is added or contacted without
    /// validation.
    OpenInvite(String),
    /// The invitation link of the displayed server has just been copied (F104).
    InviteCopied,
    /// Validates the password asked again.
    ConfirmPassword,
    /// Displays a server, alone on screen (F06, F165).
    SelectServer(ServerId),
    /// Displays the home: "Home" tab of the top bar, or
    /// "← Home" in a server (F164, F165).
    OpenHome,
    /// Displays the "Your servers" tab of the top bar (F164).
    OpenServers,
    /// Click on the room named by the call bar: goes back to the
    /// call view (F166).
    OpenCall,
    /// Click on a home card: displays this server on its most
    /// active channel (F153).
    OpenHomeCard(ServerId),
    /// Retries the stopped connection of a server.
    Reconnect(ServerId),
    /// Asks to remove a server from the list; a confirmation follows
    /// (F70).
    RemoveServer(ServerId),
    /// Confirms the requested removal.
    ConfirmRemoveServer,
    /// Opens the chat of a channel, text or voice (F06, F11).
    SelectChannel(ChannelId),
    /// Loads the previous history page (F32).
    LoadOlder,
    /// Jumps to a message of a channel of the displayed server (F214): the channel
    /// opens if it was not, the thread places itself on the message and
    /// highlights it; if it is not loaded, the messages that
    /// surround it are requested. An unknown or unreadable message leaves
    /// the thread where it is, with a short message. Used for the quoted message, for
    /// pins and for search.
    JumpToMessage(ChannelId, MessageId),
    /// Loads the next page of a thread placed on an old message (F32,
    /// F214).
    LoadNewer,
    /// "Back to the latest messages" (F214).
    BackToLatest,
    /// The displayed chat thread is at the bottom, or not, according to the interface
    /// (F35, F214): after each requested scroll, and when that changes.
    /// A report from before the last requested scroll is ignored.
    ThreadScrolled(ScrollReport),
    /// Sends the current message, or the current edit (F30, F33).
    SendDraft,
    /// Edits one of one's messages (F33).
    StartEdit(MessageId),
    /// Deletes a message: one's own, or any for an admin
    /// (F33, F34).
    DeleteMessage(MessageId),
    /// Reveals a spoiler of a message of the displayed channel, by its rank in
    /// the message, for me only (F193).
    RevealSpoiler(MessageId, usize),
    /// Fingerprint alert: trust the new certificate.
    TrustCertificate,
    /// Fingerprint alert: refuse the new certificate.
    RejectCertificate,
    /// Closes the information banner.
    DismissNotice,
    /// Joins a voice channel of the displayed server and displays its chat; the
    /// active voice channel of another server is left (F07).
    JoinVoice(ChannelId),
    /// Leaves the active voice channel (hang up).
    LeaveVoice,
    /// Mutes or reopens the microphone (F21).
    ToggleMic,
    /// Mutes or reopens the headset; a muted headset also mutes the microphone (F21).
    ToggleDeafen,
    /// Click or drag on a slider bar: the value under that point,
    /// bounded and rounded to the slider's step (R6). Beyond an edge, the
    /// bound on that side. The value applies immediately, it is only
    /// saved on release.
    Slide(Slider, TrackPoint),
    /// Button released after a click or drag on a slider
    /// bar, on the bar or elsewhere: the value reached is
    /// saved, once, if it changed since the press (R6).
    ReleaseSlider(Slider),
    /// The separate window of this video moved or changed size: its
    /// place is kept (F154).
    PlaceViewerWindow(VideoId, WindowPlacement),
    /// Opens the settings page, on the audio tab (F61).
    OpenSettings,
    /// Displays a tab of the settings page (F61).
    ShowSettingsTab(SettingsTab),
    /// Filters the logs by level (F64).
    FilterLogs(LogLevelFilter),
    /// Opens or closes the advanced audio settings (F146).
    ToggleAdvancedAudio,
    /// Click on the version number, with the number of rapid clicks
    /// counted by the system: the third opens the logs (F149).
    ClickVersion(usize),
    /// Folder chosen for the log export (F148).
    ExportLogs(PathBuf),
    /// Opens or closes the menu on the displayed server's name (F65).
    ToggleServerMenu,
    /// Chooses the microphone (F22).
    SelectInput(DeviceChoice),
    /// Chooses the audio output (F22).
    SelectOutput(DeviceChoice),
    /// Noise reduction level (F126).
    SetNoiseReduction(NoiseReduction),
    /// Microphone activation mode (F99).
    SetActivation(Activation),
    /// Waits for the next key or mouse button to make it
    /// the push-to-talk key (F100), like "Change" on its
    /// row of the "Shortcuts" tab.
    StartKeyCapture,
    /// Keyboard key pressed during input (F100).
    CaptureKey(KeyPress),
    /// Mouse button pressed during input, with the modifiers
    /// held at the click (F100, F143).
    CaptureMouse(MouseButton, Modifiers),
    /// Modifiers held, at each press or release of one of them,
    /// during input (F100, F143).
    ModifiersChanged(Vec<ModifierKey>),
    /// "Change" on a shortcuts row: waits for the next
    /// key or mouse button, with its modifiers for
    /// the microphone and headset (F142, F143).
    EditShortcut(ShortcutLine),
    /// "Clear" on a shortcuts row (F142).
    ClearShortcut(ShortcutLine),
    /// Starts the microphone test (F127).
    StartMicTest,
    /// Stops the test recording, which is then replayed, or the
    /// playback (F127).
    StopMicTest,
    /// Enables or disables echo cancellation (F23).
    ToggleEchoCancellation,
    /// Interface sounds: general checkbox, switches and "Listen" (F60,
    /// F357 to F359).
    Cues(CueIntent),
    /// Closed microphone alert (F446).
    Unheard(UnheardIntent),
    /// Theme chosen in the "Appearance" tab (F161).
    SetTheme(ThemeChoice),
    /// "Fixed backdrop" in the "Appearance" tab (F498).
    ToggleFixedBackdrop,
    /// Language chosen in the "Appearance" tab (F186).
    SetLanguage(LanguageChoice),
    /// System appearance, given by the interface at launch and at
    /// each of its changes (F162).
    SystemAppearance(Appearance),
    /// Path chosen in a native file picker.
    PathChosen(PathBuf),
    /// Exports the identity to the typed path.
    ExportIdentity,
    /// Imports the identity from the typed path; asks for confirmation first.
    ImportIdentity,
    /// Confirms the import that replaces the current identity.
    ConfirmImport,
    /// Opens the input of the first-start admin token (F42).
    OpenAdminToken,
    /// Sends the typed admin token.
    RedeemToken,
    /// Admin menu.
    Admin(AdminIntent),
    /// Voice moderation from a participant's card, for an admin
    /// (F108, F110, F111); the server remains the sole judge of rights.
    Moderate(Moderation),
    /// One's own screen share (F117–F124).
    Share(ShareIntent),
    /// The videos one watches (F461 to F468).
    Video(VideoIntent),
    /// One's own webcam (F471, F476).
    Webcam(WebcamIntent),
    /// Launcher: what to share, seen before it goes out (F448 to F455).
    Launcher(LauncherIntent),
    /// Click on an entry of "Talking about you": displays this room of this
    /// server (F170).
    OpenHomeChannel(ServerId, ChannelId),
    /// "Join" on a home card, "Join the call" or
    /// "Back to the call" of the calm home: displays the server and
    /// joins this voice room (F169, F171).
    JoinFromHome(ServerId, ChannelId),
    /// "See the {n} other mentions": unfolds "Talking about you"
    /// (F170).
    ShowAllMentions,
    /// "Amis en ligne" of the home (F372 to F375).
    Friends(FriendsIntent),
    /// Arrangement of the "Your servers" tab (F173 to F179).
    Library(LibraryIntent),
    /// Emojis and reactions (F203 to F210).
    React(ReactIntent),
    /// Pinned messages of the displayed channel (F217, F218).
    Pins(PinIntent),
    /// Replies: "Reply", cancelling the strip, F216 box
    /// (F211, F216).
    Reply(ReplyIntent),
    /// Search in the messages of the displayed server (F220, F222).
    Search(SearchIntent),
    /// Menu of a message (F226).
    MessageMenu(MessageMenuIntent),
    /// Dropdown (F484).
    Select(SelectIntent),
    /// Files attached to the draft (F234, F235).
    Files(FilesIntent),
    /// GIF library: picker tab and admin menu (F250 to F252).
    Gifs(GifIntent),
    /// Storage of the server, its cleanups and retention (F255 to F260).
    Storage(StorageIntent),
    /// Picture of the server, for an admin (F361, F362).
    ServerPhoto(ServerPhotoIntent),
    /// Profile: nickname (F278 to F283).
    Profile(ProfileIntent),
    /// Card of a member (F306 to F311).
    MemberCard(MemberCardIntent),
    /// Link previews: warning before opening, "Hide" box (F387, F396).
    LinkPreview(LinkPreviewIntent),
    /// "Direct messages" section of the displayed server (F323, F325).
    Direct(DirectIntent),
    /// The main window and the settings that touch the system (F324,
    /// F350, F355).
    Desktop(DesktopIntent),
    /// The notifications: their settings, levels and what the system
    /// says of them (F341 to F349).
    Notify(NotifyIntent),
    /// Quits the client for real, whatever the close button does: the
    /// voice is left and every server disconnected first (F356).
    Quit,
}
