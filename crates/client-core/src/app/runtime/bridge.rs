//! Bridge between the audio chain and the server manager: encoded
//! frames towards the active voice channel, received frames towards playback, and
//! the watched share's sound (F122) towards playback. The voices and the music of
//! the channel (F544) arrive together and leave apart. Small tasks, without a
//! shared lock: the receive targets are published by `watch`es.

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audio::VoiceLink;
use crate::servers::{ServerFrame, VoiceIo, VoiceSender};
use crate::voice::{IncomingFrame, MusicFrame, VoiceFrame};

/// Where to put received frames back: an input of the running audio engine.
type Target<T> = Option<mpsc::Sender<T>>;

/// Where to put back what the voice session receives.
type VoiceTarget = Option<(mpsc::Sender<IncomingFrame>, mpsc::Sender<MusicFrame>)>;

/// Share sound frames awaiting (a second and a half).
const SHARE_FRAMES: usize = 64;

/// Bridge held by the application engine.
pub(super) struct VoiceBridge {
    outgoing: VoiceSender,
    target: watch::Sender<VoiceTarget>,
    incoming: JoinHandle<()>,
    pump: Option<JoinHandle<()>>,
    /// Stable input of the watched share's sound: the share chain does not
    /// have to follow the audio engine's starts.
    share: mpsc::Sender<IncomingFrame>,
    share_target: watch::Sender<Target<IncomingFrame>>,
    share_forward: JoinHandle<()>,
}

impl VoiceBridge {
    /// Plugs in the frames received from the manager; without an audio engine, they
    /// are dropped.
    pub(super) fn new(io: VoiceIo) -> Self {
        let (target, watched) = watch::channel(None);
        let incoming = tokio::spawn(forward_incoming(io.incoming, watched));
        let (share, share_frames) = mpsc::channel(SHARE_FRAMES);
        let (share_target, share_watched) = watch::channel(None);
        let share_forward = tokio::spawn(forward_share(share_frames, share_watched));
        Self {
            outgoing: io.outgoing,
            target,
            incoming,
            pump: None,
            share,
            share_target,
            share_forward,
        }
    }

    /// Input of the watched share's sound, played by the running audio
    /// engine; without an engine, the frames are dropped.
    pub(super) fn share_audio(&self) -> mpsc::Sender<IncomingFrame> {
        self.share.clone()
    }

    /// Links an audio engine that has just started.
    pub(super) fn attach(&mut self, link: VoiceLink) {
        self.detach();
        self.target.send_replace(Some((link.incoming, link.music)));
        self.share_target.send_replace(Some(link.share));
        let sender = self.outgoing.clone();
        let mut outgoing = link.outgoing;
        self.pump = Some(tokio::spawn(async move {
            while let Some(frame) = outgoing.recv().await {
                sender.send(frame);
            }
        }));
    }

    /// Detaches the stopped audio engine.
    pub(super) fn detach(&mut self) {
        self.target.send_replace(None);
        self.share_target.send_replace(None);
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
    }
}

impl Drop for VoiceBridge {
    fn drop(&mut self) {
        self.incoming.abort();
        self.share_forward.abort();
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
    }
}

/// Hands each received frame to the running audio engine, without waiting: if
/// its queue is full, the frame is lost (the jitter buffer masks it).
async fn forward_incoming(
    mut frames: mpsc::Receiver<ServerFrame>,
    target: watch::Receiver<VoiceTarget>,
) {
    while let Some(frame) = frames.recv().await {
        let target = target.borrow();
        let Some((voices, music)) = target.as_ref() else {
            continue;
        };
        match frame.frame {
            VoiceFrame::Member(frame) => deliver(voices, frame),
            VoiceFrame::Music(frame) => deliver(music, frame),
        }
    }
}

/// Same thing for the watched share's sound.
async fn forward_share(
    mut frames: mpsc::Receiver<IncomingFrame>,
    target: watch::Receiver<Target<IncomingFrame>>,
) {
    while let Some(frame) = frames.recv().await {
        if let Some(engine) = target.borrow().as_ref() {
            deliver(engine, frame);
        }
    }
}

fn deliver<T>(engine: &mpsc::Sender<T>, frame: T) {
    if engine.try_send(frame).is_err() {
        tracing::debug!("playback queue full: frame lost");
    }
}
