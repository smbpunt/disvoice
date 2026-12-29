//! Music of the voice channels, as it is sent (F544): each has its piece, its
//! regular beat and its frames in advance. Neither a member nor a voice: it
//! has a track of its own (`TrackSource::Music`).
//!
//! - `cue`: the orders of the playback task, and what it is told of them.
//! - `player`: what plays in one channel; `grid`: its beat; `sound` and
//!   `advance`: its frames; `desk`: what is asked of the program. Pure, but for
//!   the queue to the program.
//!
//! All of it runs in the voice task: a beat only copies a pointer to each
//! listener, and nothing here waits.

mod advance;
mod cue;
mod desk;
mod grid;
mod player;
mod sound;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::ChannelId;

use crate::clock::Timer;
use crate::music::sound::{SoundEvent, Supply};
pub(crate) use cue::{Cue, CueId, Motion, PATIENCE, Piece, SoundReport, Sounded};
use desk::Desk;
pub(crate) use player::Beat;
use player::Player;

/// What an order changes to the track of the music in its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum Track {
    /// Music starts there: everyone must have one.
    Wanted,
    Unchanged,
}

/// Music of every voice channel.
pub(crate) struct Music {
    timer: Arc<dyn Timer>,
    desk: Desk,
    channels: BTreeMap<ChannelId, Player>,
    reports: Vec<SoundReport>,
}

impl Music {
    /// Nothing plays; `timer` paces it, the one of the playback task.
    pub(crate) fn new(timer: Arc<dyn Timer>) -> Self {
        Self {
            timer,
            desk: Desk::default(),
            channels: BTreeMap::new(),
            reports: Vec::new(),
        }
    }

    /// Does this channel have music, paused or not?
    pub(crate) fn plays_in(&self, channel: ChannelId) -> bool {
        self.channels.contains_key(&channel)
    }

    /// Follows an order of the playback task; `None`: nothing is left to play
    /// there.
    pub(crate) fn follow(&mut self, channel: ChannelId, cue: Option<Cue>) -> Track {
        let now = self.timer.elapsed();
        match (cue, self.channels.get_mut(&channel)) {
            (Some(cue), Some(player)) => {
                player.follow(cue, now, &mut self.desk);
                Track::Unchanged
            }
            (Some(cue), None) => {
                let player = Player::starting(cue, now, &mut self.desk);
                self.channels.insert(channel, player);
                Track::Wanted
            }
            (None, _) => {
                if let Some(player) = self.channels.remove(&channel) {
                    player.end(&self.desk);
                }
                Track::Unchanged
            }
        }
    }

    /// Takes what comes from the program. Gives what it can do from now on, if
    /// that changed: the playback task learns it from here, in order with what
    /// becomes of each piece.
    pub(crate) fn hear(&mut self, event: SoundEvent) -> Option<Supply> {
        match event {
            SoundEvent::Arrived {
                line,
                refused_until,
            } => {
                self.desk.arrived(line, refused_until);
                self.reconnect();
            }
            SoundEvent::Left { at } => {
                self.desk.left(at);
                self.reconnect();
            }
            SoundEvent::Refused { until } => self.desk.refused(until),
            SoundEvent::Stream(stream, event) => {
                // Of a piece closed meanwhile, nobody wants it.
                let mut players = self.channels.values_mut();
                if let Some(sound) = players.find_map(|player| player.sound(stream)) {
                    sound.hear(event);
                }
                return None;
            }
        }
        Some(self.desk.supply())
    }

    fn reconnect(&mut self) {
        let now = self.timer.elapsed();
        for player in self.channels.values_mut() {
            player.reconnect(now, &mut self.desk);
        }
    }

    /// When there is something to do, as the loop of the task counts.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let deadlines = self.channels.values();
        let at = deadlines
            .filter_map(|player| player.deadline(&self.desk))
            .min()?;
        Some(Instant::now() + at.saturating_sub(self.timer.elapsed()))
    }

    /// Sends every frame that is due, with the instant when it was.
    pub(crate) fn play(&mut self, mut send: impl FnMut(ChannelId, &Beat, Instant)) {
        let (now, instant) = (self.timer.elapsed(), Instant::now());
        let mut told = Vec::new();
        for (channel, player) in &mut self.channels {
            while let Some(beat) = player.beat(now, &mut self.desk, &mut told) {
                let late: Duration = now.saturating_sub(beat.at);
                send(
                    *channel,
                    &beat,
                    instant.checked_sub(late).unwrap_or(instant),
                );
            }
            let reports = told.drain(..).map(|(id, at, what)| SoundReport {
                channel: *channel,
                id,
                at,
                what,
            });
            self.reports.extend(reports);
        }
    }

    /// What there is to tell the playback task since the last call.
    pub(crate) fn take_reports(&mut self) -> Vec<SoundReport> {
        std::mem::take(&mut self.reports)
    }
}
