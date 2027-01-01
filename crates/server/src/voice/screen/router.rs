//! Router of the screen tasks: the single owner of the rules (`relay`). The
//! shards hand it what they receive, it answers with who gets it. It touches
//! no packet: one task is enough for all, and every decision on a stream
//! (cap, gap, key frame) is taken once for all its viewers.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{UserId, VideoLimits};
use str0m::media::MediaData;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;

use super::inspect::Contents;
use super::messages::{Delivery, Order, ShardEvent};
use super::peer::SessionId;
use super::relay::{Fanout, FrameInfo, Target, may_open};
use super::stream::{Content, Incoming, Stream};
use super::{Command, IDLE_WAKEUP, VoiceEvent, shard_of};
use crate::voice::DATAGRAM_BATCH;
use crate::voice::presence::Participant;
use crate::voice::views::ViewsLowered;

/// Queues of a shard.
pub(super) struct ShardLink {
    pub(super) orders: mpsc::UnboundedSender<Order>,
    /// Bounded: an overloaded shard loses pictures, the server does not fill
    /// its memory with them.
    pub(super) deliveries: mpsc::Sender<Delivery>,
}

/// Runs the router until the shards end.
pub(super) async fn run(
    mut router: Router,
    mut commands: mpsc::UnboundedReceiver<Command>,
    mut events: mpsc::UnboundedReceiver<ShardEvent>,
) {
    loop {
        let now = Instant::now();
        let deadline = router.fanout.next_deadline(now);
        let deadline = deadline.unwrap_or(now + IDLE_WAKEUP);
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { break };
                router.execute(command, Instant::now());
            }
            event = events.recv() => {
                let Some(event) = event else { break };
                router.on_event(event);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(event) = events.try_recv() else { break };
                    router.on_event(event);
                }
            }
            () = tokio::time::sleep_until(deadline.into()) => {}
        }
        let now = Instant::now();
        router.adapt(now);
        router.request_keyframes(now);
    }
}

/// Rules of the relay, and the way to the shards.
pub(super) struct Router {
    fanout: Fanout,
    /// Seats in voice, held by the voice task: user → WebSocket session that
    /// occupies it.
    seats: HashMap<UserId, u64>,
    /// Open `screen` session of each user.
    sessions: HashMap<UserId, SessionId>,
    shards: Vec<ShardLink>,
    /// Way to the voice task, which tells the viewers and the senders.
    lowered: mpsc::UnboundedSender<ViewsLowered>,
    targets: Vec<Target>,
    due: Vec<Stream>,
}

impl Router {
    /// No seat, no session; the videos are held within these limits.
    pub(super) fn new(
        limits: VideoLimits,
        shards: Vec<ShardLink>,
        lowered: mpsc::UnboundedSender<ViewsLowered>,
    ) -> Self {
        Self {
            fanout: Fanout::new(limits),
            seats: HashMap::new(),
            sessions: HashMap::new(),
            shards,
            lowered,
            targets: Vec::new(),
            due: Vec::new(),
        }
    }

    fn execute(&mut self, command: Command, now: Instant) {
        match command {
            Command::Voice(event) => self.on_voice(event, now),
            Command::Offer {
                who,
                local_ip,
                sdp,
                tracks,
                reply,
            } => {
                let Participant { user, serial } = who;
                let seat = self.seats.get(&user).copied();
                if let Err(refusal) = may_open(seat, serial, self.fanout.has_use(user)) {
                    let _ = reply.send(Err(refusal));
                    return;
                }
                let order = Order::Offer {
                    who,
                    local_ip,
                    sdp,
                    tracks,
                    reply,
                };
                self.order(user, order);
            }
            Command::Candidate {
                who,
                candidate,
                reply,
            } => {
                let order = Order::Candidate {
                    who,
                    candidate,
                    reply,
                };
                self.order(who.user, order);
            }
            Command::Limits(limits) => self.fanout.set_limits(limits, now),
        }
    }

    /// Applies a change decided by the voice task.
    fn on_voice(&mut self, event: VoiceEvent, now: Instant) {
        match event {
            VoiceEvent::Seated {
                who: Participant { user, serial },
                ..
            } => {
                self.seats.insert(user, serial);
            }
            VoiceEvent::Left(user) => {
                self.seats.remove(&user);
                self.fanout.left(user);
                self.order(user, Order::Close(user));
            }
            VoiceEvent::ShareStarted(user, audio) => self.fanout.start_share(user, audio, now),
            VoiceEvent::ShareUpdated(user, audio) => self.fanout.update_share(user, audio),
            VoiceEvent::WebcamStarted(user) => self.fanout.start_webcam(user, now),
            VoiceEvent::VideoStopped(video) => self.fanout.stop(video),
            VoiceEvent::Views(user, views) => self.fanout.set_views(user, &views),
        }
    }

    fn on_event(&mut self, event: ShardEvent) {
        match event {
            ShardEvent::Tracks {
                user,
                session,
                roles,
            } => {
                if roles.is_empty() {
                    self.sessions.remove(&user);
                } else {
                    self.sessions.insert(user, session);
                }
                self.fanout.set_tracks(user, roles);
            }
            ShardEvent::Picture {
                stream,
                contents,
                incoming: Incoming { frame, at, place },
            } => {
                drop(place);
                self.relay_picture(stream, contents, &frame, at);
            }
            ShardEvent::Sound(user, Incoming { frame, at, place }) => {
                drop(place);
                let bytes = frame.data.len();
                self.fanout.sound(user, bytes, at, &mut self.targets);
                // A sound lost by an overloaded shard calls for nothing.
                self.deliver(Content::Sound, &frame, |_, _| {});
            }
            ShardEvent::PictureMissed(stream) => self.fanout.picture_missed(stream),
            ShardEvent::PictureLost { user, slot } => self.fanout.picture_lost(user, slot),
            ShardEvent::Estimate { user, kbps, at } => {
                // Of someone who just left: nothing to keep.
                if self.seats.contains_key(&user) {
                    self.fanout.estimated(user, kbps, at);
                }
            }
        }
    }

    /// Relays a picture received at `at` to those who watch its stream.
    fn relay_picture(
        &mut self,
        stream: Stream,
        contents: Contents,
        frame: &Arc<MediaData>,
        at: Instant,
    ) {
        let info = FrameInfo {
            bytes: frame.data.len(),
            contents,
            contiguous: frame.contiguous,
        };
        self.fanout.picture(stream, info, at, &mut self.targets);
        let content = Content::Picture(stream.video.kind, stream.version);
        self.deliver(content, frame, |fanout, lost| {
            fanout.undelivered(stream, contents.is_keyframe(), lost);
        });
    }

    /// Hands a frame to the shards of `self.targets`; `on_loss` gets those of
    /// a shard whose queue is full.
    fn deliver(
        &mut self,
        content: Content,
        frame: &Arc<MediaData>,
        on_loss: impl Fn(&mut Fanout, &[Target]),
    ) {
        let count = self.shards.len();
        for (index, shard) in self.shards.iter().enumerate() {
            let targets: Vec<(SessionId, Target)> = self
                .targets
                .iter()
                .filter(|target| shard_of(target.viewer, count) == index)
                .filter_map(|target| Some((*self.sessions.get(&target.viewer)?, *target)))
                .collect();
            if targets.is_empty() {
                continue;
            }
            let delivery = Delivery {
                content,
                frame: Arc::clone(frame),
                targets,
            };
            if let Err(TrySendError::Full(lost)) = shard.deliveries.try_send(delivery) {
                tracing::debug!("frame dropped: screen shard {index} lagging");
                let lost: Vec<Target> = lost.targets.iter().map(|(_, target)| *target).collect();
                on_loss(&mut self.fanout, &lost);
            }
        }
    }

    /// Serves less to the viewers whose link is too slow, and more again to
    /// those whose link allows it (F487).
    fn adapt(&mut self, now: Instant) {
        self.fanout.adapt(now);
        let adapted = self.fanout.take_adapted();
        for (user, desired) in adapted.desires {
            self.order(user, Order::Desire(user, desired));
        }
        for lowered in adapted.lowered {
            // Voice task stopped: the server is stopping.
            let _ = self.lowered.send(lowered);
        }
    }

    /// Sends the key frame requests due to the senders.
    fn request_keyframes(&mut self, now: Instant) {
        self.fanout.take_keyframe_requests(now, &mut self.due);
        for stream in &self.due {
            self.order(stream.video.user, Order::RequestKeyframe(*stream));
        }
    }

    fn order(&self, user: UserId, order: Order) {
        if let Some(shard) = self.shards.get(shard_of(user, self.shards.len())) {
            // Shard stopped: the server is stopping.
            let _ = shard.orders.send(order);
        }
    }
}

#[cfg(test)]
mod tests;
