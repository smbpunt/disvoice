//! Changes of what the session sees: whole view refreshed, or layout
//! changed.

use disvoice_protocol::{CategoryInfo, ChannelInfo, ServerSnapshot};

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
        *self = Self::from_snapshot(self.me, role, server);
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
}
