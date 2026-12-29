//! The queues in the right column (F528), when the banners move, and the
//! notice of the music lost (F549).

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, PlaybackEvent, PlaybackMedia, PlaybackRequest, PlaybackStopReason, Role,
};

use super::super::super::command::Command;
use super::super::super::panels::Panel;
use super::super::super::playback::{self, BarShown};
use super::super::super::states::ServerStates;
use super::super::super::window_follow::WindowOf;
use super::super::AppModel;
use super::super::share_viewer::ViewerPlace;
use super::super::side::Side;
use super::{QueueOf, playing, request};
use crate::desktop::WindowSeen;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Do I see the queues of this voice channel (F543)? From inside, or as an
/// admin.
pub(crate) fn sees_queue(state: &ServerState, channel: ChannelId) -> bool {
    state.role() == Role::Admin || state.active_voice_channel() == Some(channel)
}

impl AppModel {
    /// Opens a queue of a channel in the right column, in the place of the
    /// other. It is asked for: that of another channel may not have been told
    /// to me.
    pub(super) fn open_queue(&mut self, of: QueueOf, states: &dyn ServerStates) -> Vec<Command> {
        let ((server, channel_id), _) = of;
        if self.selected() != Some(server)
            || !states
                .state(server)
                .is_some_and(|state| sees_queue(state, channel_id))
        {
            return Vec::new();
        }
        self.show_side(Side::Queue(of));
        let fetch = PlaybackRequest::FetchPlayback { channel_id };
        vec![request(server, fetch)]
    }

    pub(super) fn close_queue(&mut self) {
        if self.side.shown.queue().is_some() {
            self.show_side(Side::Members);
        }
    }

    /// After each action or event: the queue closes with its channel, with
    /// the right to see it, and when another server is shown.
    pub(super) fn settle_queue(&mut self, states: &dyn ServerStates) {
        let Some(((server, channel), _)) = self.side.shown.queue() else {
            return;
        };
        let elsewhere = self.selected().is_some_and(|shown| shown != server);
        // Cut from the server, it stays with what it knows.
        let gone = states.state(server).is_some_and(|state| {
            // Reconnecting, my channel is mine before the server says so.
            let mine = states.active_voice() == Some((server, channel));
            state.channel(channel).is_none() || !(mine || sees_queue(state, channel))
        });
        if elsewhere || gone {
            self.close_queue();
        }
    }

    /// The music of my channel is lost (F549): said in the call, until I close
    /// the notice, leave the channel, or music plays again.
    pub(in super::super) fn playback_told(
        &mut self,
        server: ServerId,
        event: &PlaybackEvent,
        states: &dyn ServerStates,
    ) {
        match event {
            PlaybackEvent::PlaybackStopped {
                channel_id,
                reason: PlaybackStopReason::MusicLost,
                removed,
            } => {
                let place = (server, *channel_id);
                if states.active_voice() == Some(place) {
                    self.playback.lost = Some((place, *removed));
                }
            }
            PlaybackEvent::PlaybackChanged {
                channel_id,
                media: PlaybackMedia::Music,
                current: Some(_),
            } => {
                let lost = &mut self.playback.lost;
                lost.take_if(|(place, _)| *place == (server, *channel_id));
            }
            PlaybackEvent::PlaybackChanged { .. }
            | PlaybackEvent::PlaybackQueueChanged { .. }
            | PlaybackEvent::PlaybackQueued { .. }
            | PlaybackEvent::PlaybackFailed { .. }
            | PlaybackEvent::PlaybackSearchResults { .. }
            | PlaybackEvent::PlaybackStatus { .. } => {}
        }
    }

    /// Connected again: the queue of a channel where I am not is no longer
    /// told to me. Off screen, it closes rather than wait for nobody.
    pub(in super::super) fn queue_after_cut(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let queue = self.side.shown.queue();
        let Some(of) = queue.filter(|((at, _), _)| *at == server) else {
            return Vec::new();
        };
        if self.selected() == Some(server) {
            return self.open_queue(of, states);
        }
        self.close_queue();
        Vec::new()
    }

    /// Time left before a banner on screen moves (F528): once a second, and
    /// nothing at all without a banner in sight or while nothing advances.
    pub(crate) fn banner_moves_in(&self, states: &dyn ServerStates) -> Option<Duration> {
        let windows = &self.share.follow.windows;
        let main = !matches!(self.panel, Some(Panel::Settings(_)))
            && self.launcher.is_none()
            && windows.seen(WindowOf::Main) == WindowSeen::Visible;
        let now = self.storage.clock.now();
        let banners = if main {
            self.banners(states)
        } else {
            Vec::new()
        };
        // The bar of the fullscreen may be gone, not that of the separate window
        // left behind.
        let bar =
            self.playback.bar_shown(now) == BarShown::Shown || self.playback.place().window_open();
        let apart = self.banner_apart(states).filter(|_| bar);
        let due = banners.into_iter().chain(apart).filter_map(|of| {
            let playing = playing(of, states)?;
            playback::moves_in(&playing.clock, playing.entry.duration_ms, now)
        });
        due.min()
    }

    /// The banners of the call view, if it is on screen. While I watch there,
    /// the music has none: it would take the room of the player, which would
    /// pause and close (F521, F532). It is then in its queue.
    pub(crate) fn banners_in_call(&self, states: &dyn ServerStates) -> Vec<QueueOf> {
        let Some(place) = states.active_voice().filter(|_| self.call_shown(states)) else {
            return Vec::new();
        };
        let watching = self.playback.watch.is_some() && self.playback.place() == ViewerPlace::Call;
        let kinds = PlaybackMedia::ALL.into_iter();
        kinds
            .filter(|media| !watching || *media == PlaybackMedia::Video)
            .map(|media| (place, media))
            .collect()
    }

    /// The banners that have a place in the main window: those of the call
    /// view, then that of the open queue, unless it is already there.
    pub(super) fn banners(&self, states: &dyn ServerStates) -> Vec<QueueOf> {
        let mut banners = self.banners_in_call(states);
        let queue = self.side.shown.queue();
        let shown = queue.filter(|(place, _)| self.selected() == Some(place.0));
        banners.extend(shown.filter(|of| !banners.contains(of)));
        banners
    }

    /// That of the windows of the player, while one is seen (F535).
    pub(super) fn banner_apart(&self, states: &dyn ServerStates) -> Option<QueueOf> {
        let voice = states.active_voice();
        let seen = voice.filter(|_| self.player_seen_apart(states));
        seen.map(|place| (place, PlaybackMedia::Video))
    }
}
