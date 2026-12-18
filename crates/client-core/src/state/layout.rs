//! Changes of what the session sees: whole view refreshed, or layout
//! changed; files settings of the server and its channels.

use disvoice_protocol::{
    CategoryInfo, ChannelId, ChannelInfo, FileLimits, FilePolicy, GifLibraryState, ServerSnapshot,
    StorageAlert,
};

use super::ServerState;

impl ServerState {
    /// What the session sees has changed: the state is replaced, unread messages and
    /// presences included. The role is the one the user list
    /// gives for oneself.
    pub(super) fn view_refreshed(&mut self, server: &ServerSnapshot) {
        let role = server
            .users
            .iter()
            .find(|user| user.user_id == self.me)
            .map_or(self.role, |user| user.role);
        let renamed = std::mem::take(&mut self.renamed);
        *self = Self::from_snapshot((self.me, self.nickname.clone()), role, server);
        self.renamed = renamed;
        self.follow_renamed_users();
    }

    pub(super) fn layout_changed(&mut self, categories: &[CategoryInfo], channels: &[ChannelInfo]) {
        self.categories = categories.to_vec();
        self.channels = channels.to_vec();
        // A deleted channel takes its history and unread messages with it.
        self.chats
            .retain(|id, _| channels.iter().any(|channel| channel.id == *id));
        // The participants of a deleted channel leave it, its shares
        // with them.
        self.voice.layout_changed(channels);
        self.shares.retain(|share| {
            channels
                .iter()
                .any(|channel| channel.id == share.channel_id)
        });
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

    /// Who may send files in a channel (F236); `None` for an unknown
    /// channel.
    pub fn channel_files(&self, channel_id: ChannelId) -> Option<FilePolicy> {
        self.channel(channel_id).map(|channel| channel.files)
    }
}
