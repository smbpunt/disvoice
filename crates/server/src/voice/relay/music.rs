//! Music in the relay (F544): its track, opened for all those of a channel once
//! something plays there, and its frames, sent to them only.

use disvoice_protocol::{ChannelId, TrackSource};

use super::{Notice, Relay};
use crate::music::sound::SoundEvent;
use crate::voice::music::{Cue, Track};
use crate::voice::outbox::Outbox;

impl Relay {
    /// Follows an order of the playback task on the music of `channel`. The
    /// track stays after the last piece: a line of an offer is never given
    /// back, and ten pieces launched one by one would leave ten of them.
    pub(crate) fn follow_cue(&mut self, channel: ChannelId, cue: Option<Cue>) {
        match self.music.follow(channel, cue) {
            Track::Wanted => {}
            Track::Unchanged => return,
        }
        for user in self.presence.members(channel) {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.tracks_mut().open(TrackSource::Music);
            }
            self.renegotiate(user);
        }
    }

    /// Takes what comes from the music program.
    pub(crate) fn hear_music(&mut self, event: SoundEvent) {
        let supply = self.music.hear(event);
        self.notices.extend(supply.map(Notice::Supply));
    }

    /// Sends the frames that are due to those of their channel, and only to
    /// them.
    pub(crate) fn play_music(&mut self, outbox: &mut Outbox) {
        let Self {
            music,
            presence,
            peers,
            queue,
            scratch,
            ..
        } = self;
        music.play(|channel, beat, due| {
            for listener in presence.seated(channel) {
                if let Some(peer) = peers.get_mut(&listener) {
                    peer.play(beat, due);
                    peer.poll(outbox, scratch);
                    queue.extend(scratch.drain(..).map(|frame| (listener, frame)));
                }
            }
        });
        self.relay_queued(outbox);
        let reports = self.music.take_reports().into_iter();
        self.notices.extend(reports.map(Notice::Sound));
    }
}
