//! Reading of the layout, of voice presence and of shares.

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelId, ChannelInfo, ChannelKind, HistoryMode, SelfVoice,
    ServerAccess, ShareInfo, SharePolicy, UserId, VideoBitrate,
};

use super::ServerState;

impl ServerState {
    /// Public or password-protected.
    pub fn access(&self) -> ServerAccess {
        self.access
    }

    /// Bitrate of new voice channels.
    pub fn default_bitrate(&self) -> Bitrate {
        self.default_bitrate
    }

    /// Screen-share right of a voice channel (F119); `None` for a text
    /// or unknown channel.
    pub fn channel_share(&self, channel_id: ChannelId) -> Option<SharePolicy> {
        match self.channel(channel_id)?.kind {
            ChannelKind::Voice { share, .. } => Some(share),
            ChannelKind::Text => None,
        }
    }

    /// Is this user's microphone muted by an admin (F109)?
    pub fn is_server_muted(&self, user_id: UserId) -> bool {
        self.voice.is_muted(user_id)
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

    /// Access of a channel (F73); `None` for an unknown channel.
    pub fn channel_audience(&self, channel_id: ChannelId) -> Option<ChannelAudience> {
        self.channel(channel_id).map(|channel| channel.audience)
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
            ChannelKind::Voice { bitrate, .. } => Some(bitrate),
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
}
