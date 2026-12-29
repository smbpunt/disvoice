//! One channel, with a clock moved by hand and a program that answers when it
//! is told to.

mod cadence;
mod orders;
mod program;

use std::collections::HashMap;

use disvoice_protocol::companion::{MusicFrame, StreamId};
use disvoice_protocol::{PlaybackEntryId, VideoId};
use tokio::sync::mpsc;

use super::*;
use crate::music::sound::{SoundAsk, StreamEvent};
use crate::voice::music::cue::Piece;

const FRAME: Duration = Duration::from_millis(20);

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn piece(id: u64) -> Piece {
    Piece {
        entry: PlaybackEntryId::new(id).unwrap(),
        video: VideoId::new(format!("video-{id:05}")).unwrap(),
        attempt: 0,
    }
}

/// Plays piece `id`, of `length` seconds, from its start.
fn cue(id: u64, length: u64) -> Cue {
    Cue {
        piece: piece(id),
        take: 0,
        motion: Motion::Play,
        position: Duration::ZERO,
        opens_at: Duration::ZERO,
        length: Some(s(length)),
        next: None,
    }
}

/// Frame of this rank of this piece, that says so.
fn frame(id: u64, rank: u32) -> Frame {
    let mut bytes = vec![0xFC, id as u8];
    bytes.extend(rank.to_be_bytes());
    MusicFrame::new(bytes).unwrap().into()
}

/// What was heard: when, of which piece, and which rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Heard {
    at: Duration,
    rtp_time: u64,
    piece: u64,
    rank: u32,
}

/// A channel and its program, whose pieces have these numbers of frames.
struct Bench {
    player: Player,
    desk: Desk,
    asks: mpsc::UnboundedReceiver<SoundAsk>,
    /// What was asked, in order.
    asked: Vec<SoundAsk>,
    lengths: HashMap<u64, u32>,
    open: HashMap<StreamId, u64>,
    /// Reads never answered.
    unanswered: usize,
    now: Duration,
    heard: Vec<Heard>,
    told: Vec<Told>,
}

impl Bench {
    /// Follows this cue from 0 on, with pieces of these numbers of frames.
    fn new(cue: Cue, lengths: &[(u64, u32)]) -> Self {
        let (program, asks) = mpsc::unbounded_channel();
        let mut desk = Desk::default();
        desk.arrived(program, None);
        Self {
            player: Player::starting(cue, Duration::ZERO, &mut desk),
            desk,
            asks,
            asked: Vec::new(),
            lengths: lengths.iter().copied().collect(),
            open: HashMap::new(),
            unanswered: 0,
            now: Duration::ZERO,
            heard: Vec::new(),
            told: Vec::new(),
        }
    }

    /// The program answers everything it was asked.
    fn answer(&mut self) {
        while let Ok(ask) = self.asks.try_recv() {
            self.asked.push(ask.clone());
            match ask {
                SoundAsk::Open { stream, video } => {
                    let id = video.as_str().trim_start_matches("video-");
                    self.open.insert(stream, id.parse().unwrap());
                }
                SoundAsk::Read {
                    stream,
                    from,
                    count,
                } => self.send(stream, from.get() as u32, count.get() as u32),
                SoundAsk::Close { stream } => {
                    self.open.remove(&stream);
                }
            }
        }
    }

    fn send(&mut self, stream: StreamId, from: u32, count: u32) {
        let id = self.open[&stream];
        let length = self.lengths[&id];
        let last = (from + count).min(length);
        let frames: Vec<Frame> = (from..last).map(|rank| frame(id, rank)).collect();
        if !frames.is_empty() {
            self.event(stream, StreamEvent::Frames { from, frames });
        }
        if from + count >= length {
            self.event(stream, StreamEvent::End { frames: length });
        }
    }

    fn event(&mut self, stream: StreamId, event: StreamEvent) {
        match self.player.sound(stream) {
            Some(sound) => sound.hear(event),
            None => self.unanswered += 1,
        }
    }

    /// The loop of the task wakes up now.
    fn wake(&mut self) {
        while let Some(beat) = self.player.beat(self.now, &mut self.desk, &mut self.told) {
            let bytes = beat.frame.shared();
            self.heard.push(Heard {
                at: beat.at,
                rtp_time: beat.rtp_time,
                piece: bytes[1].into(),
                rank: u32::from_be_bytes(bytes[2..6].try_into().unwrap()),
            });
        }
    }

    /// Runs the channel until `at`, the program answering at once.
    fn run_until(&mut self, at: Duration) {
        self.answer();
        while let Some(next) = self.player.deadline(&self.desk).filter(|next| *next <= at) {
            self.now = self.now.max(next);
            self.wake();
            self.answer();
        }
        self.now = at;
    }

    /// The same, but the program says nothing.
    fn run_alone_until(&mut self, at: Duration) {
        while let Some(next) = self.player.deadline(&self.desk).filter(|next| *next <= at) {
            self.now = self.now.max(next);
            self.wake();
        }
        self.now = at;
    }

    /// The program leaves.
    fn lose(&mut self) {
        self.desk.left(self.now);
        self.player.reconnect(self.now, &mut self.desk);
        self.wake();
    }

    /// Another one comes, which knows nothing, YouTube refusing its address
    /// until then.
    fn regain(&mut self, refused_until: Option<Duration>) {
        let (program, asks) = mpsc::unbounded_channel();
        self.asks = asks;
        self.desk.arrived(program, refused_until);
        self.player.reconnect(self.now, &mut self.desk);
        self.wake();
    }

    fn follow(&mut self, cue: Cue) {
        self.player.follow(cue, self.now, &mut self.desk);
    }

    /// The order in force, made another take of.
    fn retake(&mut self, motion: Motion, position: Duration) {
        let take = self.player.cue.take + 1;
        self.follow(Cue {
            take,
            motion,
            position,
            ..self.player.cue.clone()
        });
    }

    fn take_heard(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.heard)
    }

    /// What was told, without its order nor its time.
    fn take_told(&mut self) -> Vec<Sounded> {
        let told = std::mem::take(&mut self.told).into_iter();
        told.map(|(_, _, what)| what).collect()
    }

    /// Videos opened so far, in order.
    fn opened(&self) -> Vec<&str> {
        let opened = self.asked.iter().filter_map(|ask| match ask {
            SoundAsk::Open { video, .. } => Some(video.as_str()),
            SoundAsk::Read { .. } | SoundAsk::Close { .. } => None,
        });
        opened.collect()
    }
}

fn started(position: Duration) -> Sounded {
    Sounded::Started { position }
}

/// These frames follow each other, one per beat, without a gap.
fn assert_regular(heard: &[Heard]) {
    for pair in heard.windows(2) {
        assert_eq!(pair[1].at, pair[0].at + FRAME, "{pair:?}");
        assert_eq!(pair[1].rtp_time, pair[0].rtp_time + 960, "{pair:?}");
    }
}
