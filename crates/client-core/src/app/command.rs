//! Effects requested by the model, executed by the application engine
//! (server manager, files).

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ClientMessage, HistoryAnchor, MessageBody, MessageId, PinState, ServerPassword,
    ThemeId,
};

use super::audio_prefs::AudioPrefs;
use super::composer::SentReply;
use super::debug_export::ExportRequest;
use super::interface_prefs::InterfacePrefs;
use super::library::Library;
use super::themes::import::PreparedTheme;
use super::themes::library::ImportedId;
use super::themes::server::disk::DiskChange as ServerThemeDisk;
use super::themes::server::session::ImageOrder;

use crate::address::ServerAddress;
use crate::audio::{CueKind, MicTestAction};
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::i18n::AdminAction;
use crate::server_list::ServerList;
use crate::servers::ServerId;

mod video;

pub(crate) use video::{ShareCommand, ShareRequest, WebcamChoice, WebcamCommand};

/// Where a connection to open comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Server of the saved list, at launch.
    Saved,
    /// Add form.
    Form,
}

/// Reason for a request, to explain its possible failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Sending a message; the text is returned to the draft on failure.
    Send(ChannelId, MessageBody),
    /// Sending a reply (F211); the text is returned to the draft on
    /// failure, with the strip unless the targeted message no longer exists.
    Reply(SentReply),
    /// Editing a message.
    Edit,
    /// Deleting a message.
    Delete,
    /// Removing the preview of a message (F394, F395): a refusal is said in the banner.
    RemovePreview,
    /// History page of a channel.
    History(ChannelId),
    /// Page around a message, to jump to it (F214).
    Jump(ChannelId, MessageId),
    /// Start or end of speech (F25): a failure has no consequence.
    Speaking,
    /// Start or end of my priority (F430): the server may refuse it, or have
    /// ended it already (F441), without consequence.
    PrioritySpeaker,
    /// What my player tells the server (F534): refused, it goes back to what all see.
    Playback,
    /// What I ask of a playback, for everyone (F523, F524): a refusal is
    /// said; the number is that of the command written in the chat, if any.
    PlaybackOrder(Option<u64>),
    /// Admin action, named in the explanation of a refusal.
    Admin(AdminAction),
    /// First-start admin token (F42).
    Token,
    /// Screen share (F117–F124): the response counts, `ack` included.
    Share(ShareRequest),
    /// Reaction change (F207, F210): a refusal over the 5-emoji limit says F209's text.
    React,
    /// Who reacted with this emoji to this message (F208): a failure shows in the tooltip.
    Reactors(MessageId, disvoice_protocol::Emoji),
    /// Pin (`Pinned`) or unpin (`Unpinned`) a message (F217).
    Pin(PinState),
    /// Page of a channel's pinned list (F218): `None` for the
    /// most recent, otherwise those before this message.
    Pins(ChannelId, Option<MessageId>),
    /// Search results page (F222), by its request number.
    Search(u64),
    /// Message whose files are all received (F237): its `ack` ends the
    /// send, its refusal gives the message back to the composer.
    SendFiles(super::model::transfers::outbox::SendId),
    /// Edit that removes files (F238): a refusal says why. `last`: it
    /// leaves a message without text nor file, which the server refuses.
    RemoveFiles { last: bool },
    /// "Files" setting of a channel (F236).
    ChannelFiles,
    /// `cancel_upload`: a failure has no consequence (the server erases
    /// the upload after 10 minutes, or with the session).
    CancelUpload,
    /// GIF library (F250, F251): its `ack` counts too.
    Gif(GifRequest),
    /// Storage setting (retention, limits, F258, F259): a refusal is said
    /// in the admin menu.
    Storage(crate::i18n::StorageAction),
    /// `set_nickname` (F278, F283): a refusal is said in the banner.
    Nickname,
    /// Request of a member's card (F283, F296, F302, F310): its `ack`
    /// reads the profile again, a refusal is said in the banner.
    Card(super::model::member_card::CardPurpose),
    /// A part of my profile saved from the "Profile" tab (F293 to F305):
    /// its `ack` counts too.
    Profile(super::panels::profile::ProfilePart),
    /// "Hide" of a conversation (F325): its `conversation_closed` removes
    /// it, a refusal is said in the banner.
    HideConversation,
    /// "Typing…" (F327): nothing follows, a refusal is only logged.
    Typing,
    /// Management of a group or leaving it (F318, F319): what follows
    /// comes by `conversation_updated` and `conversation_closed`, a
    /// refusal is said in the banner.
    Group,
    /// Block, unblock, refuse direct messages (F335, F339): its `ack`
    /// enters the state, a refusal is said in the banner or the tab.
    Choice(crate::state::DirectChoice),
    /// The picture of the server set or removed (F361, F362): its `ack`
    /// closes the dialog, a refusal is said in it or in the banner.
    ServerPhoto(super::model::server_photo::ServerPhotoStep),
    /// Settings of the link previews read or changed from the admin menu
    /// (F398, F399): the `ack` of a change empties the field of the
    /// domain added, a refusal is said in the tab.
    PreviewSettings(super::model::preview_settings::PreviewSettingsRequest),
    /// Limits of the videos changed from the admin menu (F475): the
    /// changes made meanwhile wait for its answer, a refusal is said in the
    /// menu.
    VideoLimits,
    /// The theme of the server given or removed (F506), by its ticket: its
    /// `ack` ends the import, a refusal is said in the "Theme" tab.
    ServerTheme(u64),
}

/// Request on the GIF library.
pub(crate) use super::model::gifs::GifRequest;

impl Purpose {
    /// Does the model also wait for the `ack` of this request?
    pub(crate) fn wants_ack(&self) -> bool {
        matches!(
            self,
            Self::Share(
                ShareRequest::Start
                    | ShareRequest::Update
                    | ShareRequest::StartWebcam(_)
                    | ShareRequest::Views(_)
            ) | Self::SendFiles(_)
                | Self::Gif(_)
                | Self::Card(_)
                | Self::Profile(_)
                | Self::Choice(_)
                | Self::ServerPhoto(_)
                | Self::PreviewSettings(_)
                | Self::VideoLimits
                | Self::ServerTheme(_)
                | Self::PlaybackOrder(_)
        )
    }

    /// Reason for a history page request: a jump for `around`.
    pub(crate) fn of_history(channel: ChannelId, anchor: HistoryAnchor) -> Self {
        match anchor {
            HistoryAnchor::Around { message_id } => Self::Jump(channel, message_id),
            HistoryAnchor::Latest | HistoryAnchor::Before { .. } | HistoryAnchor::After { .. } => {
                Self::History(channel)
            }
        }
    }
}

/// What a request answered to its sender alone is for
/// ([`Command::Ask`]): its answer comes back with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// A page of GIFs (F250), by its ticket.
    Gifs(u64),
    /// Storage figures, preview or cleanup (F255, F256, F258).
    Storage(super::model::storage::StorageAsk),
    /// Profile shown by the open card, by its ticket (F307).
    Profile(u64),
    /// My profile on the server of the "Profile" tab, by its ticket.
    MyProfile(u64),
    /// A page of my conversations (F323).
    Conversations,
    /// Our direct message, from a card or the member picker (F322, F378):
    /// shown on its answer.
    OpenDirect,
    /// Our direct message, from "Amis en ligne" (F375); refused: the card.
    FriendDirect(super::intent::CardTarget, super::intent::CardAnchor),
    /// A group created from the member picker (F318): shown on its answer.
    CreateGroup,
    /// Members searched by the member picker (F321), by its ticket.
    Members(u64),
    /// My blocked members, for the "Profile" tab (F335), by its ticket.
    Blocked(u64),
    /// Theme of the server (F509), by its ticket.
    ServerTheme(u64),
    /// A launch (F514), by the number of its command: `playback_queued` or
    /// `playback_failed`, long after the `ack`.
    Launch(u64),
}

/// Effect on the launch at session start (F355).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DesktopCommand {
    /// Read whether the client is registered for the launch at session
    /// start, outside the engine task.
    ReadAutostart,
    /// Register the client for the launch at session start (`true`) or
    /// remove it, then read the registration again.
    SetAutostart(bool),
}

/// Effect on the system's notifications (F341, F346, F348).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotifyCommand {
    /// Read the authorization again, without asking (F348).
    Authorize,
    /// Show this notification, without sound (F345, F347).
    Show(crate::desktop::SystemNotification),
    /// Open the system's notification settings (F348).
    OpenSettings,
}

/// Effect to execute.
#[derive(Debug, Clone)]
pub(crate) enum Command {
    /// Add a server to the manager and connect to it.
    Connect {
        request: ConnectRequest,
        origin: Origin,
        /// Fingerprint of an invitation link, to pin (F107).
        pin: Option<Fingerprint>,
    },
    /// Send a request to the server.
    Request {
        server: ServerId,
        message: ClientMessage,
        purpose: Purpose,
    },
    /// Send a request answered to its sender alone (`storage`,
    /// `cleanup_plan`, `cleanup_applied`): the answer, or the refusal,
    /// comes back to the model with `asked`.
    Ask {
        server: ServerId,
        message: ClientMessage,
        asked: Asked,
    },
    /// Request a history page placed by `anchor` (F32, F214):
    /// the channel window takes only that one.
    FetchHistory {
        server: ServerId,
        channel: ChannelId,
        anchor: HistoryAnchor,
    },
    /// A choice the server acknowledged enters the server's state (F335,
    /// F339).
    Chosen {
        server: ServerId,
        choice: crate::state::DirectChoice,
    },
    /// Mark a channel read up to this message (F35).
    MarkRead {
        server: ServerId,
        channel: ChannelId,
        message: MessageId,
    },
    /// Retry a stopped connection.
    Reconnect(ServerId),
    /// Retry a connection with another password.
    ReconnectWithPassword {
        server: ServerId,
        password: ServerPassword,
    },
    /// Accept a server's new certificate.
    TrustCertificate {
        server: ServerId,
        presented: Fingerprint,
    },
    /// Disconnect from a server and forget it.
    Remove(ServerId),
    /// Save the server list (F05).
    SaveServers(ServerList),
    /// Join a voice channel; the active channel of another server, if any,
    /// is left (F07).
    JoinVoice {
        server: ServerId,
        channel: ChannelId,
    },
    /// Leave the active voice channel.
    LeaveVoice,
    /// Play an interface sound, locally (F58).
    Cue(CueKind),
    /// "Listen" to an interface sound from the settings (F359): played
    /// whatever the switches and the status.
    ListenCue(CueKind),
    /// Save the audio settings.
    SaveAudio(Box<AudioPrefs>),
    /// Save the interface settings (F161, F186).
    SaveInterface(InterfacePrefs),
    /// List the audio devices (F22).
    ListDevices,
    /// Start or stop the microphone test (F127).
    MicTest(MicTestAction),
    /// Export the identity to this file (F03).
    ExportIdentity(PathBuf),
    /// Import the identity from this file, which replaces the current one (F03).
    ImportIdentity(PathBuf),
    /// Screen share (F117–F124).
    Share(ShareCommand),
    /// Write the debug archive in the chosen folder (F148).
    ExportLogs(Box<ExportRequest>),
    /// Save the interface settings for the date of the last visit
    /// only (F167): a failure is only logged.
    SaveVisit(InterfacePrefs),
    /// Save the arrangement of "Your servers", in the client
    /// folder only (F179).
    SaveLibrary(Box<Library>),
    /// Read and prepare a file attached to a draft, outside the
    /// engine task (F239).
    PrepareFile(Box<super::model::attach::PrepareRequest>),
    /// Prepare the chosen profile picture outside the engine task (F298).
    PreparePhoto { ticket: u64, path: PathBuf },
    /// Send a file of a send: `begin_upload`, then its bytes (F237).
    Upload(Box<super::model::transfers::sending::UploadOrder>),
    /// Stop the uploads of a send, and cancel those the server granted
    /// (F237).
    CancelUploads {
        server: ServerId,
        send: super::model::transfers::outbox::SendId,
        uploads: Vec<disvoice_protocol::UploadId>,
    },
    /// Download a file into the download folder (F243).
    Download(Box<super::model::transfers::downloads::DownloadOrder>),
    /// Show a downloaded file in the system's file browser, otherwise its
    /// folder (F269); the path is the one the client wrote. The file is
    /// never opened.
    Reveal(std::path::PathBuf),
    /// Stop a download, its partial file removed (F243).
    CancelDownload {
        server: ServerId,
        file: disvoice_protocol::FileId,
    },
    /// Fetch a picture of the thread into memory (F240 to F242).
    Fetch(Box<super::model::transfers::pictures::FetchOrder>),
    /// Stop fetching a picture no longer wanted.
    CancelFetch {
        server: ServerId,
        picture: crate::files::picture_id::PictureId,
        part: super::model::transfers::pictures::FetchPart,
    },
    /// Fetch a picture of a GIF of the library into memory (F250).
    FetchGif(Box<super::model::gifs::pictures::GifFetchOrder>),
    /// Stop fetching a picture of a GIF no longer shown.
    CancelGifFetch {
        server: ServerId,
        gif: disvoice_protocol::GifId,
        part: super::model::transfers::pictures::FetchPart,
    },
    /// Fetch a profile picture into memory, or stop fetching one no
    /// longer shown (F300); also the picture of a server (F363).
    Photo(crate::files::photos::PhotoChange),
    /// Write or erase the last picture of a server in the client folder
    /// (F363): a failure is only logged.
    ServerPhotoDisk(super::server_photos::DiskChange),
    /// The player of the videos, in the interface (F530 to F534).
    Player(crate::player::PlayerCommand),
    /// Launch at session start (F355).
    Desktop(DesktopCommand),
    /// Read, check and prepare the chosen theme and its image outside the
    /// engine task (F500, F502).
    PrepareTheme { ticket: u64, path: PathBuf },
    /// Write an imported theme in the client folder, in place of the one of
    /// the same name (F503).
    SaveTheme(Arc<PreparedTheme>),
    /// Erase an imported theme (F504).
    ForgetTheme(ImportedId),
    /// Read the image of the imported theme just chosen (F502).
    ReadThemePicture(ImportedId),
    /// Read the image of the theme of the server just displayed (F509).
    ReadServerThemePicture(ServerAddress, ThemeId),
    /// Fetch the image of the theme of a server (F509).
    FetchThemeImage(ImageOrder),
    /// Stop fetching it.
    CancelThemeImage(ServerId, ThemeId),
    /// Write or erase the copy of the theme of a server (F509): a failure is
    /// only logged.
    ServerThemeDisk(ServerThemeDisk),
    /// The system's notifications (F341, F348).
    Notify(NotifyCommand),
    /// Save the notification settings and levels (F342, F349).
    SaveNotifications(crate::notify::NotificationPrefs),
}
