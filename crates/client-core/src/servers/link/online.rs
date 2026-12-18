//! Life of an established connection: server messages, manager
//! orders, voice frames and silence monitoring, until the
//! cut.

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, ChannelKind, ClientMessage, ErrorCode, RequestId, ServerMessage, UserId,
};
use tokio::sync::broadcast;
use tokio::time::{Instant, MissedTickBehavior};

use super::route::{Route, route};

mod pending;
mod rejoin;
mod self_voice;
use super::voice::{LegEvent, LiveSession, Seat, VoiceLeg, is_unreachable, lost_status};
use super::{Link, LinkCommand, LinkEvent};
use crate::connection::{Connection, ConnectionError, Welcome};
use crate::servers::events::{ServerFrame, VoiceStatus};
use crate::servers::files::SessionHold;
use crate::servers::policy::{ConnectionStatus, Interruption};
use crate::voice::VoiceSession;
use pending::Pending;

/// Established connection and what depends on it.
struct Online<'a> {
    link: &'a mut Link,
    connection: Connection,
    me: UserId,
    leg: VoiceLeg,
    seat: Seat,
    pending: HashMap<RequestId, Pending>,
    /// Consecutive attempts to reopen the voice session.
    voice_attempt: u32,
    /// Dropped with the connection: the file transfers stop (F230).
    session: SessionHold,
}

/// Keeps the connection alive; returns the cause of the cut, or `None` if
/// stopping was requested.
pub(super) async fn run(link: &mut Link, connection: Connection) -> Option<Interruption> {
    link.pinned = Some(connection.certificate_fingerprint());
    let welcome = connection.welcome().clone();
    let me = welcome.user_id;
    let seat = welcome
        .server
        .voice_states
        .iter()
        .find(|state| state.user_id == me)
        .map(|state| (state.channel_id, state.self_voice));
    let mut online = Online {
        me,
        link,
        connection,
        leg: VoiceLeg::Idle,
        seat: Seat::new(seat),
        pending: HashMap::new(),
        voice_attempt: 0,
        session: SessionHold::new(),
    };
    let outcome = match online.synchronize(welcome).await {
        Ok(()) => online.serve().await,
        Err(_) => Some(Interruption::Lost),
    };
    online.leg.replace(VoiceLeg::Idle).await;
    if outcome.is_none() {
        // Voluntary departure: the server also removes the voice presence.
        let _ = online.connection.close().await;
    } else if let Some(channel) = online.link.desired_voice {
        online.emit_voice(VoiceStatus::Interrupted(channel));
    }
    outcome
}

impl Online<'_> {
    /// Announces the connection and the full state, then returns to the last
    /// voice channel if it still exists (F08).
    async fn synchronize(&mut self, welcome: Welcome) -> Result<(), ConnectionError> {
        let fingerprint = self.connection.certificate_fingerprint();
        #[cfg(feature = "share")]
        let local_ip = self.connection.local_addr().ok().map(|local| local.ip());
        let rejoin = self.link.desired_voice;
        let exists =
            rejoin.is_some_and(|channel| {
                welcome.server.channels.iter().any(|known| {
                    known.id == channel && matches!(known.kind, ChannelKind::Voice { .. })
                })
            });
        self.link.follow_access(welcome.server.access);
        self.link.emit(LinkEvent::Welcome {
            welcome: Box::new(welcome),
            fingerprint,
            life: self.session.life(),
            #[cfg(feature = "share")]
            local_ip,
        });
        self.link
            .emit(LinkEvent::Status(ConnectionStatus::Connected));
        match rejoin {
            Some(channel) if exists => self.join(channel).await,
            Some(channel) => {
                self.link.desired_voice = None;
                self.emit_voice(VoiceStatus::Refused(channel, ErrorCode::NotFound));
                Ok(())
            }
            None => Ok(()),
        }
    }

    async fn serve(&mut self) -> Option<Interruption> {
        let keepalive = self.link.shared.keepalive;
        let mut ping =
            tokio::time::interval_at(Instant::now() + keepalive.interval, keepalive.interval);
        ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut outgoing_open = true;
        // Upcoming microphone and headset changes: the one already sent in
        // `join_voice` is checked on arrival in the channel (F140).
        let mut self_voice = self.link.shared.self_voice.clone();
        self_voice.mark_unchanged();
        let mut self_voice_open = true;
        loop {
            let step = tokio::select! {
                message = self.connection.next_message() => match message {
                    Ok(message) => self.on_message(message).await,
                    Err(_) => Err(Interruption::Lost),
                },
                command = self.link.commands.recv() => match command {
                    None | Some(LinkCommand::Stop) => return None,
                    Some(command) => self.on_command(command).await.map_err(|_| Interruption::Lost),
                },
                event = self.leg.next_event() => self.on_leg_event(event).await.map_err(|_| Interruption::Lost),
                frame = self.link.frames_out.recv(), if outgoing_open => {
                    match frame {
                        Ok(frame) => self.send_frame(frame),
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => outgoing_open = false,
                    }
                    Ok(())
                }
                changed = self_voice.changed(), if self_voice_open => match changed {
                    Ok(()) => self.announce_self_voice().await.map_err(|_| Interruption::Lost),
                    Err(_) => {
                        self_voice_open = false;
                        Ok(())
                    }
                },
                _ = ping.tick() => self.keep_alive().await,
            };
            if let Err(interruption) = step {
                return Some(interruption);
            }
        }
    }

    /// Ping, or cut if the server has been silent for too long.
    async fn keep_alive(&mut self) -> Result<(), Interruption> {
        if self.connection.idle_for() > self.link.shared.keepalive.timeout {
            tracing::info!(
                "{} silent: connection judged lost",
                self.link.request.address
            );
            return Err(Interruption::Lost);
        }
        self.connection.ping().await.map_err(|_| Interruption::Lost)
    }

    async fn on_message(&mut self, message: ServerMessage) -> Result<(), Interruption> {
        let lost = |_| Interruption::Lost;
        match route(&message) {
            Route::Disconnected(reason) => Err(Interruption::Disconnected(reason)),
            Route::Answer(request_id, result) if self.pending.contains_key(&request_id) => {
                self.answered(request_id, result).await.map_err(lost)
            }
            Route::UploadReady(request_id, upload) if self.pending.contains_key(&request_id) => {
                self.upload_ready(request_id, upload).await.map_err(lost)
            }
            Route::Reply(request_id) if self.pending.contains_key(&request_id) => {
                self.replied(request_id, message);
                Ok(())
            }
            Route::Signal => self.signal(&message).await.map_err(lost),
            Route::Answer(..) | Route::UploadReady(..) | Route::Reply(_) | Route::Event => {
                self.track_seat(&message).await.map_err(lost)?;
                if let ServerMessage::ServerAccessChanged { access } = &message {
                    self.link.follow_access(*access);
                }
                self.link.emit(LinkEvent::Message(Box::new(message)));
                Ok(())
            }
        }
    }

    /// Tracks our place in voice from the broadcast presence.
    async fn track_seat(&mut self, message: &ServerMessage) -> Result<(), ConnectionError> {
        if let ServerMessage::VoiceJoined {
            user_id,
            channel_id,
            self_voice,
            ..
        } = message
            && *user_id == self.me
        {
            self.seat.joined(*channel_id, *self_voice);
            self.announce_self_voice().await?;
        }
        if let ServerMessage::SelfVoiceChanged { user_id, state, .. } = message
            && *user_id == self.me
        {
            self.seat.self_voice_changed(*state);
            self.announce_self_voice().await?;
        }
        if let ServerMessage::VoiceLeft { user_id, .. } = message
            && *user_id == self.me
            && self.seat.left()
        {
            self.removed_from_voice().await;
        }
        if let ServerMessage::VoiceMoved { channel_id } = message {
            return self.moved(*channel_id).await;
        }
        Ok(())
    }

    /// WebRTC signalling: handed to the open session, response sent back.
    async fn signal(&mut self, message: &ServerMessage) -> Result<(), ConnectionError> {
        let Some(session) = self.leg.session() else {
            return Ok(());
        };
        match session.handle_server_message(message).await {
            Ok(Some(reply)) => self.send_signal(reply).await,
            Ok(None) => Ok(()),
            Err(error) => {
                tracing::debug!("voice signalling refused: {error}");
                Ok(())
            }
        }
    }

    /// The server removed us from voice (channel deleted...): we do not
    /// go back.
    async fn removed_from_voice(&mut self) {
        if self.leg.channel().is_none() {
            return;
        }
        self.link.desired_voice = None;
        self.leg.replace(VoiceLeg::Idle).await;
        self.emit_voice(VoiceStatus::Left);
    }

    async fn on_command(&mut self, command: LinkCommand) -> Result<(), ConnectionError> {
        match command {
            LinkCommand::JoinVoice(channel) => {
                let live = matches!(&self.leg, VoiceLeg::Live(live) if live.channel == channel);
                self.link.desired_voice = Some(channel);
                if !live {
                    // Voluntary request: starts again from "Connecting to voice...".
                    self.voice_attempt = 0;
                    self.join(channel).await?;
                }
            }
            LinkCommand::LeaveVoice => {
                self.link.desired_voice = None;
                self.voice_attempt = 0;
                if self.leg.channel().is_some() {
                    self.seat.will_move();
                    self.send_signal(ClientMessage::LeaveVoice).await?;
                    self.leg.replace(VoiceLeg::Idle).await;
                    self.emit_voice(VoiceStatus::Left);
                }
            }
            LinkCommand::Request { message, reply } => {
                let pending = Pending::for_request(&message, reply);
                let request_id = self.connection.send(message).await?;
                self.pending.insert(request_id, pending);
            }
            LinkCommand::BeginUpload { message, reply } => {
                let request_id = self.connection.send(message).await?;
                self.pending.insert(request_id, Pending::Upload(reply));
            }
            LinkCommand::Ask { message, reply } => {
                let request_id = self.connection.send(message).await?;
                self.pending.insert(request_id, Pending::Reply(reply));
            }
            #[cfg(feature = "share")]
            LinkCommand::Signal { message, sent } => {
                // Connection closed while sending: `sent` dropped, the caller
                // hears it as "not connected".
                let request_id = self.connection.send(message).await?;
                let _ = sent.send(Ok(request_id));
            }
            // Handled by the loop.
            LinkCommand::Stop => {}
        }
        Ok(())
    }

    async fn on_leg_event(&mut self, event: LegEvent) -> Result<(), ConnectionError> {
        match event {
            LegEvent::Frame(frame) => {
                if self.link.is_active() {
                    let frame = ServerFrame {
                        server: self.link.id,
                        frame,
                    };
                    // Late reader: the frame is lost.
                    let _ = self.link.shared.frames_in.try_send(frame);
                }
            }
            LegEvent::Connected(channel) => {
                self.leg.mark_connected();
                self.voice_attempt = 0;
                self.emit_voice(VoiceStatus::Connected(channel));
            }
            LegEvent::Ended => self.voice_lost().await,
            LegEvent::RejoinDue(channel) => self.join(channel).await?,
        }
        Ok(())
    }

    /// Voice session lost while the connection is alive: the wanted channel
    /// will be rejoined after an increasing wait.
    async fn voice_lost(&mut self) {
        let Some(channel) = self.link.desired_voice else {
            self.leg.replace(VoiceLeg::Idle).await;
            return;
        };
        self.voice_attempt += 1;
        let jitter = self.link.shared.jitter.sample();
        let delay =
            self.link
                .shared
                .reconnect
                .delay(self.voice_attempt, jitter, std::time::Duration::ZERO);
        let until = Instant::now() + delay;
        self.leg.replace(VoiceLeg::Waiting { channel, until }).await;
        self.emit_voice(lost_status(channel, self.voice_attempt));
    }

    /// Joins `channel` with a new WebRTC session.
    async fn join(&mut self, channel: ChannelId) -> Result<(), ConnectionError> {
        self.leg.replace(VoiceLeg::Idle).await;
        let local_ip = match self.connection.local_addr() {
            Ok(local) => local.ip(),
            Err(_) => return Err(ConnectionError::Closed),
        };
        let (session, offer) = match VoiceSession::start(local_ip).await {
            Ok(started) => started,
            Err(error) => {
                tracing::warn!("cannot open the voice session: {error}");
                self.voice_lost().await;
                return Ok(());
            }
        };
        self.seat.will_move();
        // Microphone and headset chosen (F140); a change between now and arrival
        // in the channel is caught up by `announce_self_voice`.
        let self_voice = self.chosen_self_voice();
        let join = self
            .connection
            .send(ClientMessage::JoinVoice {
                channel_id: channel,
                self_voice,
            })
            .await?;
        self.pending.insert(join, Pending::Join(channel));
        self.leg = VoiceLeg::Live(LiveSession::new(channel, session));
        self.send_signal(offer).await?;
        // Audio unreachable: the message stays displayed during the attempts.
        if !is_unreachable(self.voice_attempt) {
            self.emit_voice(VoiceStatus::Joining(channel));
        }
        Ok(())
    }

    /// Frame to send: only if this server carries the active channel.
    fn send_frame(&mut self, frame: crate::voice::OutgoingFrame) {
        if !self.link.is_active() {
            return;
        }
        if let Some(session) = self.leg.connected_session() {
            // File pleine : trame perdue, comme en direct.
            let _ = session.send_frame(frame);
        }
    }

    async fn send_signal(&mut self, message: ClientMessage) -> Result<(), ConnectionError> {
        let request_id = self.connection.send(message).await?;
        self.pending.insert(request_id, Pending::Signal);
        Ok(())
    }

    fn emit_voice(&self, status: VoiceStatus) {
        self.link.emit(LinkEvent::Voice(status));
    }
}
