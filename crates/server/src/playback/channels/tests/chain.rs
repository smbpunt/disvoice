//! The queue of a channel and the voice task that plays it, together, with a
//! simulated program that leaves, comes back and is refused by YouTube: what
//! is heard of ten pieces, frame by frame. The clock is moved by hand.

use std::sync::Arc;

use disvoice_protocol::companion::{CompanionFailure, MusicFrame, StreamId};
use disvoice_protocol::{PlaybackHold, RetryDelay};
use tokio::sync::mpsc;

use super::sound::{music_of, song};
use super::*;
use crate::clock::{ManualTimer, Timer};
use crate::music::sound::{Frame, SoundAsk, SoundEvent, StreamEvent};
use crate::voice::Music;

const FRAME: Duration = Duration::from_millis(20);
const PIECES: u64 = 10;
const LOST: Option<PlaybackHold> = Some(PlaybackHold::Lost);
const READY: Option<PlaybackHold> = Some(PlaybackHold::Ready);

/// Frame of this rank, that says so.
fn frame(rank: u32) -> Frame {
    let mut bytes = vec![0xFC, 0];
    bytes.extend(rank.to_be_bytes());
    MusicFrame::new(bytes).unwrap().into()
}

/// A channel with ten pieces of as many frames, and its program.
struct Chain {
    timer: Arc<ManualTimer>,
    playbacks: Playbacks,
    music: Music,
    asks: mpsc::UnboundedReceiver<SoundAsk>,
    frames: u32,
    /// Pieces opened, over the whole test.
    opened: usize,
    refused_until: Option<Duration>,
    /// When each frame was heard, and its rank.
    heard: Vec<(Duration, u32)>,
    /// Number of music given up, each time it was.
    stopped: Vec<u64>,
}

impl Chain {
    /// Everything was just launched, by Alice; a video of hers loads apart.
    fn new(seconds: u32) -> Self {
        let timer = Arc::new(ManualTimer::default());
        let mut chain = Self {
            playbacks: alice_launched(),
            music: Music::new(Arc::clone(&timer) as Arc<dyn Timer>),
            timer,
            asks: mpsc::unbounded_channel().1,
            frames: seconds * 50,
            opened: 0,
            refused_until: None,
            heard: Vec::new(),
            stopped: Vec::new(),
        };
        chain.come(None);
        for _ in 0..PIECES {
            chain.playbacks.add(song(ALICE, 1), s(0)).unwrap();
        }
        chain
    }

    fn now(&self) -> Duration {
        self.timer.elapsed()
    }

    fn hear(&mut self, event: SoundEvent) {
        let now = self.now();
        if let Some(supply) = self.music.hear(event) {
            self.playbacks.supplied(supply, now);
        }
    }

    /// A program comes, that has nothing yet.
    fn come(&mut self, refused_until: Option<u64>) {
        let (line, asks) = mpsc::unbounded_channel();
        self.asks = asks;
        self.refused_until = refused_until.map(s);
        self.hear(SoundEvent::Arrived {
            line,
            refused_until: self.refused_until,
        });
    }

    fn leave(&mut self) {
        self.asks = mpsc::unbounded_channel().1;
        self.hear(SoundEvent::Left { at: self.now() });
    }

    /// From now on, YouTube refuses what is opened.
    fn refuse(&mut self, until: u64) {
        self.refused_until = Some(s(until));
    }

    fn answer(&mut self) {
        while let Ok(ask) = self.asks.try_recv() {
            match ask {
                SoundAsk::Open { stream, .. } => {
                    self.opened += 1;
                    self.open(stream);
                }
                SoundAsk::Read {
                    stream,
                    from,
                    count,
                } => {
                    let (from, count) = (from.get() as u32, count.get() as u32);
                    self.read(stream, from, count);
                }
                SoundAsk::Close { .. } => {}
            }
        }
    }

    fn open(&mut self, stream: StreamId) {
        let now = self.now();
        let Some(until) = self.refused_until.filter(|until| *until > now) else {
            return;
        };
        self.hear(SoundEvent::Refused { until: Some(until) });
        let retry_in_ms = RetryDelay::new((until - now).as_millis() as u64).unwrap();
        let refused = CompanionFailure::AddressRefused { retry_in_ms };
        self.hear(SoundEvent::Stream(stream, StreamEvent::Failed(refused)));
    }

    fn read(&mut self, stream: StreamId, from: u32, count: u32) {
        let last = (from + count).min(self.frames);
        let frames: Vec<Frame> = (from..last).map(frame).collect();
        if !frames.is_empty() {
            self.hear(SoundEvent::Stream(
                stream,
                StreamEvent::Frames { from, frames },
            ));
        }
        if from + count >= self.frames {
            let frames = self.frames;
            self.hear(SoundEvent::Stream(stream, StreamEvent::End { frames }));
        }
    }

    /// What both tasks do when they wake up, until nothing is left to do.
    fn wake(&mut self) {
        let now = self.now();
        loop {
            self.playbacks.expire(now);
            for (channel, cue) in self.playbacks.take_cues() {
                let _ = self.music.follow(channel, cue);
            }
            self.answer();
            let heard = &mut self.heard;
            self.music.play(|_, beat, _| {
                let bytes = beat.frame.shared();
                let rank = u32::from_be_bytes(bytes[2..6].try_into().unwrap());
                heard.push((beat.at, rank));
            });
            let reports = self.music.take_reports();
            let stopped = self.playbacks.take_untold().stopped.into_iter();
            self.stopped
                .extend(stopped.map(|(_, removed)| removed.get()));
            if reports.is_empty() {
                break;
            }
            for report in reports {
                self.playbacks.sounded(report);
            }
        }
    }

    fn run_until(&mut self, at: u64) {
        self.wake();
        while self.now() < s(at) {
            self.timer.advance(FRAME);
            self.wake();
        }
    }

    fn hold(&self) -> Option<PlaybackHold> {
        let queue = &self.playbacks.queues[&music_of(1)];
        queue.told(self.now()).hold
    }

    /// Pieces that play or wait.
    fn pieces(&self) -> usize {
        let queue = self.playbacks.queues.get(&music_of(1));
        queue.map_or(0, |queue| queue.entries().count())
    }

    fn resume(&mut self) {
        let queue = &self.playbacks.queues[&music_of(1)];
        let clock = queue.told(self.now()).clock;
        let entry = queue.entries().next().unwrap().shown.entry_id.get();
        let position_ms = clock.position_ms;
        let resume = control(entry, PlaybackAction::Resume { position_ms });
        let now = self.now();
        self.playbacks.run(member(ALICE), resume, now).unwrap();
    }

    /// The frames heard are those of whole pieces, in order, none of them
    /// missing nor heard twice.
    fn assert_whole(&self) {
        let ranks = self.heard.iter().map(|(_, rank)| *rank);
        let expected = (0..self.frames).cycle().take(self.heard.len());
        assert!(ranks.eq(expected));
    }

    /// Silences between two frames: when each starts, and how long it lasts
    /// beyond a frame, both in seconds.
    fn silences(&self) -> Vec<(f64, f64)> {
        let pairs = self.heard.windows(2);
        let gaps = pairs.map(|pair| (pair[0].0, pair[1].0 - pair[0].0 - FRAME));
        let gaps = gaps.filter(|(_, gap)| !gap.is_zero());
        gaps.map(|(at, gap)| (at.as_secs_f64(), gap.as_secs_f64()))
            .collect()
    }
}

/// F549: five seconds without a program, at any moment of a piece, are not
/// heard at all.
#[test]
fn five_seconds_without_a_program_are_not_heard() {
    for lost in [1, 10, 28, 32, 45, 54, 56, 58, 59, 60, 61] {
        let mut chain = Chain::new(60);
        chain.run_until(lost);
        chain.leave();
        chain.run_until(lost + 5);
        chain.come(None);
        chain.run_until(200);
        assert_eq!(chain.silences(), [], "lost at {lost}");
        chain.assert_whole();
        assert!(chain.heard.len() > 199 * 50, "{}", chain.heard.len());
        assert_eq!(chain.pieces(), 7);
    }
}

/// F549: thirty seconds are heard, once the ten seconds in advance are over;
/// the music goes on by itself, in the same place.
#[test]
fn thirty_seconds_without_a_program_end_by_themselves() {
    for lost in [20, 55] {
        let mut chain = Chain::new(60);
        chain.run_until(lost);
        chain.leave();
        chain.run_until(lost + 8);
        assert_eq!(chain.hold(), None);
        chain.run_until(lost + 29);
        assert_eq!(chain.hold(), LOST);
        chain.run_until(lost + 30);
        chain.come(None);
        chain.run_until(lost + 60);
        assert_eq!(chain.hold(), None);
        let silences = chain.silences();
        let [(from, length)] = silences[..] else {
            panic!("{silences:?}")
        };
        let lost = lost as f64;
        assert!(
            from > lost + 8.0 && from + length < lost + 31.0,
            "{silences:?}"
        );
        chain.assert_whole();
    }
}

/// F549: after ninety seconds, nothing plays until someone resumes it; none of
/// the ten pieces is lost.
#[test]
fn ninety_seconds_without_a_program_wait_for_someone() {
    let mut chain = Chain::new(60);
    chain.run_until(20);
    chain.leave();
    chain.run_until(110);
    assert_eq!(chain.hold(), LOST);
    chain.come(None);
    let heard = chain.heard.len();
    chain.run_until(1_000);
    assert_eq!((chain.hold(), chain.pieces()), (READY, 10));
    assert_eq!((chain.heard.len(), chain.stopped.len()), (heard, 0));
    chain.resume();
    // The other nine follow, whole.
    chain.run_until(1_000 + 600);
    chain.assert_whole();
    assert_eq!(chain.heard.len(), 600 * 50);
    assert_eq!(chain.pieces(), 0);
    assert_eq!(chain.opened, 11, "each once, the first one twice");
}

/// F549: after eleven minutes, the ten pieces are gone, all at once at the
/// tenth, with a single notice; the video is still there.
#[test]
fn eleven_minutes_without_a_program_end_the_music() {
    let mut chain = Chain::new(60);
    chain.run_until(20);
    chain.leave();
    chain.run_until(619);
    assert_eq!((chain.hold(), chain.pieces()), (LOST, 10));
    chain.run_until(620);
    assert_eq!((chain.pieces(), &chain.stopped[..]), (0, &[10][..]));
    chain.run_until(680);
    chain.come(None);
    chain.run_until(1_400);
    assert_eq!((chain.stopped.len(), chain.opened), (1, 1));
    assert_eq!(entries(&chain.playbacks), [(1, 1)]);
}

/// F564: refused twice, ten then thirty minutes, the ten pieces are all heard
/// in the end; YouTube is asked once per refusal, and never during one.
#[test]
fn refusals_lose_no_piece() {
    let mut chain = Chain::new(60);
    chain.refuse(620);
    chain.run_until(20);
    let refused = |chain: &Chain| matches!(chain.hold(), Some(PlaybackHold::Refused { .. }));
    assert!(refused(&chain));
    chain.run_until(619);
    chain.resume();
    chain.run_until(620);
    assert_eq!((chain.hold(), chain.opened), (READY, 1));
    chain.refuse(2_420);
    chain.run_until(625);
    chain.resume();
    chain.run_until(2_419);
    assert_eq!((refused(&chain), chain.opened), (true, 2));
    chain.run_until(2_500);
    assert_eq!((chain.hold(), chain.pieces()), (READY, 10));
    assert_eq!(chain.heard, []);
    chain.resume();
    chain.run_until(2_500 + 602);
    chain.assert_whole();
    assert_eq!((chain.heard.len(), chain.pieces()), (600 * 50, 0));
    assert_eq!(chain.opened, 12);
}

/// F549, F564: the program leaves during a refusal and comes back still
/// refused, then no longer: at no time does the music go on by itself.
#[test]
fn a_loss_during_a_refusal_ends_with_someone() {
    let mut chain = Chain::new(60);
    chain.refuse(600);
    chain.run_until(10);
    chain.leave();
    chain.run_until(20);
    assert_eq!(chain.hold(), LOST);
    chain.come(Some(600));
    chain.run_until(30);
    let retry_in_ms = RetryDelay::new(570_000).unwrap();
    assert_eq!(chain.hold(), Some(PlaybackHold::Refused { retry_in_ms }));
    chain.run_until(700);
    assert_eq!((chain.hold(), chain.opened), (READY, 1));
    chain.resume();
    chain.run_until(710);
    assert_eq!((chain.hold(), chain.pieces()), (None, 10));
    assert!(chain.heard.len() > 400);
}
