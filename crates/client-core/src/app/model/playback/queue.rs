//! The queues in the right column (F528), when the banners move, and the
//! notice of the music lost (F549).

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, PlaybackEvent, PlaybackMedia, PlaybackRequest, PlaybackStopReason,
};

use super::super::super::command::Command;
use super::super::super::panels::Panel;
use super::super::super::playback::{self, BarShown};
use super::super::super::states::ServerStates;
use super::super::super::window_follow::WindowOf;
use super::super::AppModel;
use super::super::side::Side;
use super::{Place, QueueOf, playing, request};
use crate::desktop::WindowSeen;
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// Do I see the queues of this voice channel (F543)? From inside, or with
/// the right to moderate the voice.
pub(crate) fn sees_queue(state: &ServerState, channel: ChannelId) -> bool {
    state.may(ServerRight::ModerateVoice) || state.active_voice_channel() == Some(channel)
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
        // "File" on the card: the queue has it at its top. One already open is
        // only fetched again, after a cut.
        if self.side.shown.queue() != Some(of) {
            self.close_floating_music();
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
            PlaybackEvent::PlaybackStopped {
                reason: PlaybackStopReason::Unknown,
                ..
            }
            | PlaybackEvent::PlaybackChanged { .. }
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

    /// Time left before a banner or a card on screen moves (F528), the wait of a
    /// music held back included (F564): once a second, and nothing at all
    /// without any in sight or while nothing advances.
    pub(crate) fn banner_moves_in(&self, states: &dyn ServerStates) -> Option<Duration> {
        let windows = &self.share.follow.windows;
        let main = !matches!(self.panel, Some(Panel::Settings(_)))
            && self.launcher.is_none()
            && windows.seen(WindowOf::Main) == WindowSeen::Visible;
        let now = self.storage.clock.now();
        let banners = if main {
            self.drawn_here(states)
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
            playback::changes_in(playing, now)
        });
        due.min()
    }

    /// The video whose bar the call view has, if it is on screen. The music has
    /// none: it is on its card (F527).
    pub(crate) fn video_in_call(&self, states: &dyn ServerStates) -> Option<Place> {
        states.active_voice().filter(|_| self.call_shown(states))
    }

    /// What has its time drawn in the main window: the video of the call view,
    /// the music whose card is open, and the open queue.
    pub(super) fn drawn_here(&self, states: &dyn ServerStates) -> Vec<QueueOf> {
        let video = self.video_in_call(states);
        let video = video.map(|place| (place, PlaybackMedia::Video));
        let cards = self.music_cards();
        let cards = cards.map(|place| (place, PlaybackMedia::Music));
        let all = video.into_iter().chain(cards);
        let mut drawn: Vec<_> = all.chain(self.side.shown.queue()).collect();
        // Another page has neither card nor column.
        drawn.retain(|(place, _)| self.selected() == Some(place.0));
        drawn
    }

    /// That of the windows of the player, while one is seen (F535).
    pub(super) fn banner_apart(&self, states: &dyn ServerStates) -> Option<QueueOf> {
        let voice = states.active_voice();
        let seen = voice.filter(|_| self.player_seen_apart(states));
        seen.map(|place| (place, PlaybackMedia::Video))
    }
}
