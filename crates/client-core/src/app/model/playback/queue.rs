//! The queue in the right column (F528), when the banners move, and the
//! notice of the music lost (F549).

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, PlaybackEvent, PlaybackMedia, PlaybackRequest, PlaybackStopReason, Role,
};

use super::super::super::command::Command;
use super::super::super::panels::Panel;
use super::super::super::playback;
use super::super::super::states::ServerStates;
use super::super::super::window_follow::WindowOf;
use super::super::AppModel;
use super::super::side::Side;
use super::{Place, request};
use crate::desktop::WindowSeen;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Do I see the queue of this voice channel (F543)? From inside, or as an
/// admin.
pub(crate) fn sees_queue(state: &ServerState, channel: ChannelId) -> bool {
    state.role() == Role::Admin || state.active_voice_channel() == Some(channel)
}

impl AppModel {
    /// Opens the queue of a channel in the right column. It is asked for:
    /// that of another channel may not have been told to me.
    pub(super) fn open_queue(&mut self, place: Place, states: &dyn ServerStates) -> Vec<Command> {
        let (server, channel_id) = place;
        if self.selected() != Some(server)
            || !states
                .state(server)
                .is_some_and(|state| sees_queue(state, channel_id))
        {
            return Vec::new();
        }
        self.show_side(Side::Queue(place));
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
        let Some((server, channel)) = self.side.shown.queue() else {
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
                current: Some(current),
            } if current.entry.media == PlaybackMedia::Music => {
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
        let Some(place) = queue.filter(|place| place.0 == server) else {
            return Vec::new();
        };
        if self.selected() == Some(server) {
            return self.open_queue(place, states);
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
        let places = self.banner_places(states).into_iter().filter(|_| main);
        // The windows of the player have theirs too (F535).
        let apart = states
            .active_voice()
            .filter(|_| self.player_seen_apart(states));
        let places = places.chain([apart]).flatten();
        let due = places.filter_map(|(server, channel)| {
            let playing = states.state(server)?.playing(channel)?;
            playback::moves_in(&playing.clock, playing.entry.duration_ms, now)
        });
        due.min()
    }

    /// The channels whose banner has a place on screen: that of the call view,
    /// then that of the open queue, unless it is the same.
    pub(crate) fn banner_places(&self, states: &dyn ServerStates) -> [Option<Place>; 2] {
        let call = states.active_voice().filter(|_| self.call_shown(states));
        let queue = self.side.shown.queue();
        let queue = queue.filter(|place| self.selected() == Some(place.0) && call != Some(*place));
        [call, queue]
    }
}
