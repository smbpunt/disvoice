//! Voice: presence in channels (F12), "who speaks" (F25), WebRTC
//! SFU relay (str0m) on a single UDP port, voice moderation (F108 to
//! F111), music of the channels (F544), screen shares (F117 to F125),
//! webcams (F470) and what everyone watches (F461).
//!
//! These tasks share the UDP port:
//! - the receive loop, the only one to read the port: it routes each
//!   datagram by (user, session) (`demux`) to the task that
//!   owns the session;
//! - the voice task owns the state (presence, announced videos,
//!   `voice` sessions) and judges the rights when it acts, by the last table
//!   received from the database thread. The WebSocket sessions talk to it by messages;
//!   it answers through the session registry (`hub`), keeps the
//!   screen tasks informed of the seats, videos and views, and the playback
//!   task (`playback`) of the seats. It sends the frames of music at their
//!   beat (`music`), as the playback task orders;
//! - the screen tasks (`screen`) own the `screen` sessions and relay
//!   the videos, in a runtime of their own: video never goes through the
//!   voice task nor holds its threads, and thus does not delay voice.
//!
//! The server never decodes anything: it relays the frames, those of the voices
//! and those of the music program.

mod demux;
mod handle;
mod link;
mod music;
mod mutes;
mod orders;
mod outbox;
mod peer;
mod presence;
pub(crate) mod priority_requests;
mod receive;
mod relay;
pub(crate) mod requests;
mod rights;
mod screen;
mod sdp;
mod shares;
mod speakers;
#[cfg(test)]
mod tests;
mod tracks;
mod versions;
pub(crate) mod video_requests;
mod views;
mod watchers;
mod webcams;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{ErrorCode, UserId, VideoLimits};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::clock::Timer;
use crate::hub::{HubClosed, HubHandle, Scope};
use crate::music::sound::SoundInbox;
use crate::playback::PlaybackHandle;
use demux::Datagram;
pub(crate) use handle::VoiceHandle;
use handle::{Command, Reply};
use link::Endpoint;
use outbox::Outbox;

use crate::announce::Announced;
pub(crate) use music::{Cue, CueId, Motion, Music, PATIENCE, Piece, SoundReport, Sounded};
pub(crate) use mutes::{MuteRevision, MuteRevisions};
pub(crate) use orders::{Moderation, VideoOrder, VoiceSnapshot};
use orders::{moderate, seat, video};
pub(crate) use presence::{Participant, Seat};
use relay::{Notice, Relay};
pub(crate) use screen::VoiceEvent;
pub(crate) use views::VideoId;
use views::ViewsLowered;
use webcams::Webcams;

/// Capacity of the voice command queue.
const COMMAND_CAPACITY: usize = 1024;

/// Maximum wait between two looks at the sessions (`Relay::tick`).
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Datagrams waiting for each task; beyond that, the receive
/// loop drops the datagram rather than blocking.
const DATAGRAM_QUEUE: usize = 4096;

/// Already arrived datagrams handled in a row before yielding to the
/// commands and deadlines.
const DATAGRAM_BATCH: usize = 64;

/// Voice tasks started: what is needed to stop them and wait until they
/// have released the UDP port. Dropping it also stops the tasks, like the
/// listening loop when the server is dropped.
pub(crate) struct VoiceTask {
    stop: oneshot::Sender<()>,
    tasks: [JoinHandle<()>; 2],
    screen: screen::ScreenTasks,
}

impl VoiceTask {
    /// Stops the receive loop, which stops the voice and screen
    /// tasks (the remaining WebRTC sessions are abandoned), and
    /// waits for the UDP port to close.
    pub(crate) async fn stop(self) {
        // The loop may have stopped by itself.
        let _ = self.stop.send(());
        for task in self.tasks {
            if let Err(error) = task.await {
                tracing::warn!("voice task stopped: {error}");
            }
        }
        self.screen.stopped().await;
    }
}

/// Music of the channels: where its sound comes from, and what paces it.
pub(crate) struct MusicSetup {
    /// Sound of the music program.
    pub(crate) inbox: SoundInbox,
    /// That of the playback task: both speak of the same time.
    pub(crate) timer: Arc<dyn Timer>,
}

/// Starts the voice tasks on the already opened UDP port. `announced`
/// is the public address to announce to clients, kept up to date (NAT,
/// Docker); `playback` learns the seats and what happens to the `music`;
/// `muted`: the mutes kept in the database (F109); `limits`: those of the videos (F125, F474).
pub(crate) fn spawn(
    socket: UdpSocket,
    announced: Announced,
    (hub, playback): (HubHandle, PlaybackHandle),
    music: MusicSetup,
    muted: HashSet<UserId>,
    limits: VideoLimits,
) -> std::io::Result<(VoiceHandle, VoiceTask)> {
    let endpoint = Endpoint::new(socket.local_addr()?, announced);
    receive::enlarge_buffer(&socket);
    let socket = Arc::new(socket);
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let (routes, route_changes) = mpsc::unbounded_channel();
    let (voice_datagrams, voice_inbox) = mpsc::channel(DATAGRAM_QUEUE);
    let (lowered, lowered_views) = mpsc::unbounded_channel();
    let screen_setup = screen::Setup {
        socket: Arc::clone(&socket),
        crypto: Arc::clone(&crypto),
        endpoint: endpoint.clone(),
        limits,
        routes: routes.clone(),
        lowered,
    };
    let (screen, screen_datagrams, screen_tasks) = screen::spawn(screen_setup)?;
    let webcams = Webcams::new(limits.webcams_per_channel);
    let kept = (webcams, Music::new(music.timer));
    let relay = Relay::new(crypto, endpoint, muted, routes, screen.clone(), kept);
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    let outbox = Outbox::new(Arc::clone(&socket));
    let inboxes = Inboxes {
        datagrams: voice_inbox,
        commands: receiver,
        lowered_views,
        sound: music.inbox,
    };
    let voice_task = tokio::spawn(run(outbox, inboxes, relay, (hub, playback)));
    let (stop, stopped) = oneshot::channel();
    let targets = receive::Targets {
        voice: voice_datagrams,
        screen: screen_datagrams,
    };
    let receive_task = tokio::spawn(receive::run(socket, route_changes, targets, stopped));
    let task = VoiceTask {
        stop,
        tasks: [receive_task, voice_task],
        screen: screen_tasks,
    };
    Ok((VoiceHandle { commands, screen }, task))
}

/// What the voice task listens to.
struct Inboxes {
    datagrams: mpsc::Receiver<Datagram>,
    commands: mpsc::Receiver<Command>,
    lowered_views: mpsc::UnboundedReceiver<ViewsLowered>,
    sound: SoundInbox,
}

async fn run(
    mut outbox: Outbox,
    mut inboxes: Inboxes,
    mut relay: Relay,
    (hub, playback): (HubHandle, PlaybackHandle),
) {
    // A session closed by its client has no deadline left: this look is what
    // drops it, and ends the priority of its user (F441). Neither datagrams
    // nor commands push it back.
    let mut next_look = Instant::now() + IDLE_WAKEUP;
    loop {
        let deadline = relay
            .next_deadline()
            .map_or(next_look, |next| next.min(next_look));
        let mut answered = None;
        tokio::select! {
            datagram = inboxes.datagrams.recv() => {
                // Receive loop stopped: end of the task.
                let Some(datagram) = datagram else { break };
                relay.receive(&mut outbox, datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = inboxes.datagrams.try_recv() else { break };
                    // A batch may take longer than a beat, which does not wait.
                    relay.play_music(&mut outbox);
                    relay.receive(&mut outbox, datagram);
                }
            },
            () = outbox.writable(), if !outbox.is_empty() => outbox.drain(Instant::now()),
            command = inboxes.commands.recv() => {
                let Some(command) = command else { break };
                answered = execute(&mut relay, command);
                relay.announce_views(Instant::now());
                relay.flush(&mut outbox);
            }
            Some(lowered) = inboxes.lowered_views.recv() => {
                relay.lower_views(lowered);
                relay.announce_views(Instant::now());
            }
            Some(event) = inboxes.sound.recv() => relay.hear_music(event),
            () = tokio::time::sleep_until(deadline.into()) => {
                let now = Instant::now();
                relay.tick(&mut outbox, now);
                relay.announce_views(now);
                next_look = now + IDLE_WAKEUP;
            }
        }
        // At each turn, whatever woke the task up.
        relay.play_music(&mut outbox);
        deliver(&hub, &playback, relay.take_notices()).await;
        // The response goes out after the messages it caused.
        if let Some((reply, result)) = answered {
            let _ = reply.send(result);
        }
    }
}

/// Runs a command; returns the response to send once the signaling messages
/// are transmitted.
fn execute(relay: &mut Relay, command: Command) -> Option<(Reply, Result<(), ErrorCode>)> {
    let now = Instant::now();
    match command {
        Command::Seat { change, reply } => Some((reply, seat(relay, change, now))),
        Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        } => Some((reply, relay.offer(who, local_ip, &sdp, now))),
        Command::Answer { who, sdp, reply } => Some((reply, relay.answer(who, &sdp, now))),
        Command::Candidate {
            who,
            candidate,
            reply,
        } => Some((reply, relay.candidate(who, &candidate))),
        Command::Speaking { who, state, reply } => Some((reply, relay.set_speaking(who, state))),
        Command::Snapshot { reply } => {
            let _ = reply.send(relay.snapshot());
            None
        }
        Command::Moderate { order, reply } => Some((reply, moderate(relay, order, now))),
        Command::Video { order, reply } => Some((reply, video(relay, order))),
        Command::VideoLimits { limits, reply } => {
            relay.set_video_limits(limits);
            Some((reply, Ok(())))
        }
        Command::CatchUp { reader } => {
            relay.catch_up(reader);
            None
        }
        Command::Priority { who, state, reply } => Some((reply, relay.set_priority(who, state))),
        Command::Rights(table) => {
            relay.follow(table, now);
            None
        }
        Command::SeatOf { who, reply } => {
            let _ = reply.send(relay.seat_of(who));
            None
        }
        Command::Music { channel, cue } => {
            relay.follow_cue(channel, cue, now);
            None
        }
    }
}

/// Passes the signaling messages on to the session registry, and the seats
/// and the music to the playback task, without waiting for it.
async fn deliver(hub: &HubHandle, playback: &PlaybackHandle, notices: Vec<Notice>) {
    for notice in notices {
        if pass(hub, playback, notice).await.is_err() {
            tracing::warn!("session registry stopped: voice signaling lost");
            return;
        }
    }
}

async fn pass(hub: &HubHandle, playback: &PlaybackHandle, notice: Notice) -> Result<(), HubClosed> {
    match notice {
        Notice::Channel(channel, message) => hub.broadcast(Scope::Channel(channel), message).await,
        Notice::Departure(channel, user, message) => {
            hub.broadcast(Scope::Departure { channel, user }, message)
                .await
        }
        Notice::Present {
            channel,
            sessions,
            message,
        } => hub.tell_present(channel, sessions, message).await,
        Notice::Watchers {
            channel,
            sharer,
            reader,
            message,
        } => {
            let scope = Scope::Watchers {
                channel,
                sharer,
                reader,
            };
            hub.broadcast(scope, message).await
        }
        Notice::To(user, message) => hub.send_to(user, message).await,
        Notice::Everyone(message) => hub.broadcast(Scope::Everyone, message).await,
        Notice::GuestEntered(user, channel) => hub.enter_guest(user, channel).await,
        Notice::GuestLeft(user, channel) => hub.leave_guest(user, channel).await,
        Notice::InVoice(user, in_voice) => hub.set_in_voice(user, in_voice).await,
        Notice::Seat(event) => {
            playback.notify(event);
            Ok(())
        }
        Notice::Sound(report) => {
            playback.sounded(report);
            Ok(())
        }
        Notice::Supply(supply) => {
            playback.supplied(supply);
            Ok(())
        }
    }
}
