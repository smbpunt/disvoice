//! Reading of the layout, of voice presence and of shares.

use disvoice_protocol::{
    Bitrate, ChannelId, ChannelInfo, ChannelKind, HistoryMode, SelfVoice, ServerAccess, ShareInfo,
    UserId, VideoBitrate,
};

use super::ServerState;
use super::voice::MicLock;

impl ServerState {
    /// Public or password-protected.
    pub fn access(&self) -> ServerAccess {
        self.access
    }

    /// Is this user's microphone muted by an admin (F109)?
    pub fn is_server_muted(&self, user_id: UserId) -> bool {
        self.voice.is_muted(user_id)
    }

    /// What keeps this user's microphone closed: an admin (F109), or a channel
    /// where they only listen (F605).
    pub fn mic_lock(&self, user_id: UserId) -> Option<MicLock> {
        self.voice.mic_lock(user_id)
    }

    /// Microphone and headset chosen in voice (F140); `None` outside voice.
    pub fn self_voice(&self, user_id: UserId) -> Option<SelfVoice> {
        self.voice.self_voice(user_id)
    }

    /// Screen shares in progress, in the order of their announcement (F120).
    pub fn shares(&self) -> &[ShareInfo] {
        &self.shares
    }

    /// Bitrate ceiling of a screen share (F125).
    pub fn share_max_bitrate(&self) -> VideoBitrate {
        self.video_limits.share_bitrate
    }

    /// History of a channel (F53); `None` for an unknown channel.
    pub fn channel_history(&self, channel_id: ChannelId) -> Option<HistoryMode> {
        self.channel(channel_id).map(|channel| channel.history)
    }

    /// Channel of my layout, if it is there.
    pub(crate) fn channel(&self, channel_id: ChannelId) -> Option<&ChannelInfo> {
        self.channels
            .iter()
            .find(|channel| channel.id == channel_id)
    }

    /// Bitrate of a voice channel; `None` for a text or unknown channel.
    pub fn channel_bitrate(&self, channel_id: ChannelId) -> Option<Bitrate> {
        match self.channel(channel_id)?.kind {
            ChannelKind::Voice { bitrate } => Some(bitrate),
            ChannelKind::Text => None,
        }
    }

    /// Voice channel of a user (F12).
    pub fn voice_channel_of(&self, user_id: UserId) -> Option<ChannelId> {
        self.voice.channel_of(user_id)
    }

    /// Voice channel where we ourselves are.
    pub fn active_voice_channel(&self) -> Option<ChannelId> {
        self.voice.channel_of(self.me)
    }

    /// Bitrate of the active voice channel, on which to set the encoder (F26).
    pub fn active_bitrate(&self) -> Option<Bitrate> {
        self.channel_bitrate(self.active_voice_channel()?)
    }

    /// Participants of a voice channel, by increasing identifier (F12).
    pub fn voice_participants(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.voice.participants(channel_id)
    }

    /// Is this user speaking in my voice channel (F25)? Always no for
    /// another channel: the server does not tell it (F171).
    pub fn is_speaking(&self, user_id: UserId) -> bool {
        self.voice.is_speaking(user_id)
    }

    /// Is this user online or in voice for me, or in one of my conversations?
    /// Otherwise a visitor knows only the name of an author (X207).
    #[cfg_attr(
        not(feature = "share"),
        allow(dead_code, reason = "read by `app` (`share`)")
    )]
    pub(crate) fn meets(&self, user_id: UserId) -> bool {
        let mut mine = self.conversations().list().iter();
        self.users().iter().any(|known| known.user_id == user_id)
            || mine.any(|conversation| conversation.participant(user_id).is_some())
    }
}
