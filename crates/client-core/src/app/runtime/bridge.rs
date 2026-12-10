//! Bridge between the audio chain and the server manager: encoded
//! frames towards the active voice channel, received frames towards playback, and
//! the watched share's sound (F122) towards playback. Small tasks, without a
//! shared lock: the receive targets are published by `watch`es.

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audio::VoiceLink;
use crate::servers::{ServerFrame, VoiceIo, VoiceSender};
use crate::voice::IncomingFrame;

/// Where to put received frames back: the running audio engine's input.
type Target = Option<mpsc::Sender<IncomingFrame>>;

/// Share sound frames awaiting (a second and a half).
const SHARE_FRAMES: usize = 64;

/// Bridge held by the application engine.
pub(super) struct VoiceBridge {
    outgoing: VoiceSender,
    target: watch::Sender<Target>,
    incoming: JoinHandle<()>,
    pump: Option<JoinHandle<()>>,
    /// Stable input of the watched share's sound: the share chain does not
    /// have to follow the audio engine's starts.
    share: mpsc::Sender<IncomingFrame>,
    share_target: watch::Sender<Target>,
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
        self.target.send_replace(Some(link.incoming));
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
    target: watch::Receiver<Target>,
) {
    while let Some(frame) = frames.recv().await {
        deliver(&target, frame.frame);
    }
}

/// Same thing for the watched share's sound.
async fn forward_share(mut frames: mpsc::Receiver<IncomingFrame>, target: watch::Receiver<Target>) {
    while let Some(frame) = frames.recv().await {
        deliver(&target, frame);
    }
}

fn deliver(target: &watch::Receiver<Target>, frame: IncomingFrame) {
    if let Some(engine) = target.borrow().as_ref()
        && engine.try_send(frame).is_err()
    {
        tracing::debug!("file de lecture pleine : trame perdue");
    }
}
