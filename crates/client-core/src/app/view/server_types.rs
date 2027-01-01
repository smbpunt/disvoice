//! A server on screen: its header, its rooms by categories, its menu
//! (F65, F180), and what the centre displays (F181, F184).

use disvoice_protocol::ChannelId;

use super::super::intent::{AdminIntent, Intent, LevelTarget, NotifyIntent};
use super::call_types::{CallView, MembersView};
use super::{ChatView, MusicView, ParticipantView, PlayingView, ShareItemView, WebcamItemView};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;
use crate::i18n::{Lang, ServersLabel};
use crate::servers::ServerId;

/// Centre of a synchronized server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CenterView {
    /// Chat of the displayed channel, voice room included when its chat was
    /// opened (F184).
    Chat(Box<ChatView>),
    /// Call view: the displayed channel is the voice room one is in (F181).
    Call(Box<CallView>),
    /// Server without a channel.
    NoChannel,
}

/// Synchronized server: rooms on the left (F180), chat or call view in the
/// centre (F181, F184), online members on the right (F183).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerView {
    /// Serveur.
    pub id: ServerId,
    /// Server name.
    pub name: String,
    /// Initials and tint of the server tile (F160, F180).
    pub monogram: Monogram,
    /// Picture of the server, once in memory (F363).
    pub photo: Option<PhotoKey>,
    /// « {n} en ligne · {m} membres » (F180, F314).
    pub online: String,
    /// Reconnection in progress: the displayed state may be late.
    pub banner: Option<String>,
    /// Channels by categories (F10, F180).
    pub groups: Vec<ChannelGroup>,
    /// "Direct messages" section, under the channels (F323).
    pub direct: Option<super::DirectSectionView>,
    /// What the centre shows: chat of the displayed channel or call view.
    pub center: CenterView,
    /// Online members column (F183), or the participants of the
    /// displayed conversation (F323).
    pub members: MembersView,
    /// What the right column shows: the members, or the list of
    /// pinned messages of the displayed chat (F183, F218).
    pub side: super::SideView,
    /// User nickname on this server.
    pub me: String,
    /// Initials and tint of my avatar, at the bottom of the rooms (F180).
    pub me_monogram: Monogram,
    /// My picture, once in memory (F300).
    pub me_photo: Option<PhotoKey>,
    /// "In voice · {room}" when I am in voice on this server (F180).
    pub my_voice: Option<String>,
    /// Adjustable microphone and headset at the bottom of the rooms (F180): outside a call
    /// only; in a call, they are in the call bar (F182).
    pub mute_in_panel: bool,
    /// The user is admin of this server.
    pub admin: bool,
    /// Name of my highest role (X216).
    pub role: String,
    /// My avatar of the bottom panel and its status menu (F284).
    pub status_menu: super::StatusMenuView,
    /// Menu on the server name (F65): its entries when it is open.
    pub menu: Option<Vec<ServerMenuItem>>,
    /// The "Notifications" menu of the server or one of its places, open
    /// (F342).
    pub level_menu: Option<super::LevelMenuView>,
    /// Server invitation link (F104), as soon as its fingerprint is
    /// known.
    pub invite: Option<String>,
    /// Storage almost full, for an admin (F260).
    pub storage_alert: Option<super::StorageAlertView>,
}

impl ServerView {
    /// Chat displayed in the centre, if there is one (not behind the call
    /// view).
    pub fn chat(&self) -> Option<&ChatView> {
        match &self.center {
            CenterView::Chat(chat) => Some(chat),
            CenterView::Call(_) | CenterView::NoChannel => None,
        }
    }
}

/// Entry of the menu on the server name (F65), by role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerMenuItem {
    /// Copy the invitation link (F104), for any member: the interface
    /// copies [`ServerView::invite`] then sends the action.
    CopyInvite,
    /// Open the administration menu (F40), for an admin.
    Administration,
    /// Open the dialog of the picture of the server (F361), for an admin
    /// of a server that enables it (F366).
    ServerPhoto,
    /// Enter the first-start admin token (F42), for a member.
    AdminToken,
    /// Its "Notifications" menu (F342), for every member.
    Notifications,
    /// Remove the server from the list (F70), for all roles: the same
    /// confirmation as "Remove this server" of the offline screen.
    Remove,
}

impl ServerMenuItem {
    /// Label of the entry in the interface language (F188).
    pub fn text(self, lang: Lang) -> &'static str {
        ServersLabel::MenuItem(self).text(lang)
    }

    /// Action sent when the entry is chosen in the menu of
    /// `server`.
    pub fn intent(self, server: ServerId) -> Intent {
        match self {
            ServerMenuItem::CopyInvite => Intent::InviteCopied,
            ServerMenuItem::Administration => Intent::Admin(AdminIntent::Open),
            ServerMenuItem::ServerPhoto => {
                Intent::ServerPhoto(super::super::intent::ServerPhotoIntent::Open(server))
            }
            ServerMenuItem::AdminToken => Intent::OpenAdminToken,
            ServerMenuItem::Notifications => {
                Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Server))
            }
            ServerMenuItem::Remove => Intent::RemoveServer(server),
        }
    }
}

/// Category and its channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelGroup {
    /// Category name; absent for channels outside a category.
    pub name: Option<String>,
    /// Channels, in order.
    pub channels: Vec<ChannelItem>,
}

/// Type de canal (F11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKindView {
    /// Texte seul.
    Text,
    /// Voice, with its own chat.
    Voice,
}

/// What the displayed chat belongs to: a channel, or one of my direct
/// messages (F323).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatKindView {
    /// A channel of the layout, text or voice.
    Channel(ChannelKindView),
    /// A direct message: its title is the other participant.
    Direct,
}

/// The displayed chat relative to the call (R7): that of the voice room one
/// is in has, in its header, a button that goes back to the call view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatCall {
    /// Chat of a text room, or of a voice room one is not in.
    Outside,
    /// Chat of the voice room one is in, call established or being
    /// connected: the call view is hidden, not cut (F184).
    InCall,
}

impl ChatCall {
    /// Place of the chat `shown` (server and channel) when the active voice, all
    /// servers combined, is `voice` (F07): the call starts as soon as the
    /// request to join, connection included.
    pub(crate) fn of(shown: (ServerId, ChannelId), voice: Option<(ServerId, ChannelId)>) -> Self {
        if voice == Some(shown) {
            ChatCall::InCall
        } else {
            ChatCall::Outside
        }
    }

    /// Action of the header button: go back to the call view, like the
    /// room of the call bar (F166); no button outside the call.
    pub fn back_to_call(self) -> Option<Intent> {
        match self {
            ChatCall::InCall => Some(Intent::OpenCall),
            ChatCall::Outside => None,
        }
    }
}

/// Channel of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelItem {
    /// Canal.
    pub id: ChannelId,
    /// Nom.
    pub name: String,
    /// Text or voice.
    pub kind: ChannelKindView,
    /// Unreads (F35), absent if there are none.
    pub unread: Option<String>,
    /// Unreads that mention me (F115), apart from the counter.
    pub mentions: Option<String>,
    /// Number of participants of a voice channel (F180); nothing for a
    /// text channel nor for an empty voice room.
    pub count: Option<String>,
    /// Displayed channel.
    pub selected: bool,
    /// Participants of a voice channel (F12), and who speaks (F25).
    pub participants: Vec<ParticipantView>,
    /// Active voice channel of the user (F07).
    pub in_voice: bool,
    /// Screen shares in progress in a voice channel (F120).
    pub shares: Vec<ShareItemView>,
    /// The music of a voice channel (F527), beside its participants: it is not
    /// one of them. A click opens its card.
    pub music: Option<MusicView>,
    /// Its video (F527), only read here.
    pub video: Option<PlayingView>,
    /// Webcams on in a voice channel, for an admin alone (F477).
    pub webcams: Vec<WebcamItemView>,
    /// "Watch all" (F461), offered under several shares.
    pub watch_all: Option<Intent>,
    /// Action of a click on the channel: display a text channel, join
    /// a voice channel.
    pub action: Intent,
    /// Set to "Nothing" (F343): a crossed bell, no unread pill.
    pub muted: bool,
    /// Right click: its "Notifications" menu (F342).
    pub level_menu: Intent,
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ServerId = ServerId(1);
    const B: ServerId = ServerId(2);

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).expect("canal")
    }

    /// R7: only the chat of the voice room one is in is "in the call";
    /// not another channel of the same server (text room or other voice
    /// room), nor the same channel of another server, nor anything outside a call.
    #[test]
    fn only_the_joined_voice_channel_chat_is_in_the_call() {
        let voice = Some((A, channel(2)));
        assert_eq!(ChatCall::of((A, channel(2)), voice), ChatCall::InCall);
        assert_eq!(ChatCall::of((A, channel(1)), voice), ChatCall::Outside);
        assert_eq!(ChatCall::of((A, channel(5)), voice), ChatCall::Outside);
        assert_eq!(ChatCall::of((B, channel(2)), voice), ChatCall::Outside);
        assert_eq!(ChatCall::of((A, channel(2)), None), ChatCall::Outside);
    }

    /// R7: the button goes back to the call view like the call bar;
    /// outside the call, no button.
    #[test]
    fn back_to_call_opens_the_call_only_in_the_call() {
        assert_eq!(ChatCall::InCall.back_to_call(), Some(Intent::OpenCall));
        assert_eq!(ChatCall::Outside.back_to_call(), None);
    }
}

/// Summarized connection state, for a colour pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionBadge {
    /// First connection in progress.
    Connecting,
    /// Connected.
    Online,
    /// Reconnection in progress.
    Reconnecting,
    /// Stopped.
    Offline,
}

/// Added server, as the tests read it; the interface shows
/// [`LibraryCard`](super::LibraryCard).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerItem {
    /// Server.
    pub id: ServerId,
    /// Initials and tint of the server tile (F160), drawn from its
    /// name (from its address before the first connection).
    pub monogram: Monogram,
    /// Server name, or its address before the first connection.
    pub name: String,
    /// State pill.
    pub badge: ConnectionBadge,
    /// State in full words (tooltip).
    pub status: String,
    /// Unreads of the whole server (F35), absent if there are none.
    pub unread: Option<String>,
    /// Unreads of the server that mention me (F115), apart from the counter.
    pub mentions: Option<String>,
    /// The active voice channel is on this server (F07).
    pub in_voice: bool,
}
