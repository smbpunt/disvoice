//! Changes of what the session sees: whole view refreshed, or layout
//! changed; files settings of the server and its channels.

use std::time::Instant;

use disvoice_protocol::{
    CategoryInfo, ChannelId, ChannelInfo, FileLimits, FilePolicy, GifLibraryState, ServerSnapshot,
    StorageAlert,
};

use super::ServerState;

impl ServerState {
    /// What the session sees has changed: the state is replaced, unread messages and
    /// presences included. The role is the one the user list
    /// gives for oneself.
    pub(super) fn view_refreshed(&mut self, server: &ServerSnapshot, now: Instant) {
        let role = server
            .users
            .iter()
            .find(|user| user.user_id == self.me)
            .map_or(self.role, |user| user.role);
        let renamed = std::mem::take(&mut self.renamed);
        let conversations = std::mem::take(&mut self.conversations);
        let controls = std::mem::take(&mut self.controls);
        let wanted = std::mem::take(&mut self.wanted);
        let lowered = std::mem::take(&mut self.lowered);
        let playbacks = std::mem::take(&mut self.playbacks);
        let voice = self.voice.clone();
        *self = Self::from_snapshot((self.me, self.nickname.clone()), role, server, now);
        self.renamed = renamed;
        // Not in the snapshot, and not sent again.
        self.wanted = wanted;
        self.lowered = lowered;
        self.playbacks.keep_told(playbacks);
        self.follow_requesters();
        self.voice.keep_priority(&voice);
        // My conversations are not in the layout: they stay, their unread
        // those of the snapshot.
        self.conversations = conversations.refreshed(std::mem::take(&mut self.conversations));
        // My blocks and my refusal are not in the snapshot; its features
        // are the server's.
        self.keep_controls(controls);
        self.follow_renamed_users();
        self.forget_playbacks_of_gone_channels();
        self.follow_queues_told(self.me);
    }

    pub(super) fn layout_changed(&mut self, categories: &[CategoryInfo], channels: &[ChannelInfo]) {
        self.categories = categories.to_vec();
        let before = std::mem::replace(&mut self.channels, channels.to_vec());
        // A deleted channel takes its history and unread messages with it;
        // my conversations are not in the layout.
        let mut chats = std::mem::take(&mut self.chats);
        chats.retain(|id, _| self.keeps_chat(*id, channels));
        self.chats = chats;
        self.reset_changed_histories(&before);
        // The participants of a deleted channel leave it, its videos
        // with them.
        self.voice.layout_changed(channels);
        self.forget_videos_of_gone_channels();
        self.forget_playbacks_of_gone_channels();
    }

    /// The history setting of a channel decides what I can read there (F55):
    /// changed, its messages and its pinned ones are to be requested again.
    fn reset_changed_histories(&mut self, before: &[ChannelInfo]) {
        for old in before {
            let now = self.channel(old.id).map(|channel| channel.history);
            if now.is_some_and(|now| now != old.history)
                && let Some(chat) = self.chats.get_mut(&old.id)
            {
                chat.reset_window();
            }
        }
    }

    /// Limits of the files on this server (F234, F259).
    pub fn file_limits(&self) -> FileLimits {
        self.file_limits
    }

    /// Is the GIF library of this server enabled (F252)?
    pub fn gif_library(&self) -> GifLibraryState {
        self.gif_library
    }

    /// Storage alert of the server (F260); always `none` for a member.
    pub fn storage_alert(&self) -> StorageAlert {
        self.storage_alert
    }

    /// Who may send files in a place of chat (F236): every participant
    /// of a conversation (F317); `None` for an unknown place.
    pub fn channel_files(&self, channel_id: ChannelId) -> Option<FilePolicy> {
        self.place(channel_id).map(super::places::PlaceInfo::files)
    }
}
