//! Vie d'une connexion établie : messages du serveur, ordres du
//! gestionnaire, trames vocales et surveillance du silence, jusqu'à la
//! coupure.

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, ChannelKind, ClientMessage, ErrorCode, RequestId, ServerMessage, UserId,
};
use tokio::sync::{broadcast, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use super::route::{Route, route};
use super::voice::{LegEvent, LiveSession, Seat, VoiceLeg, is_unreachable, lost_status};
use super::{Link, LinkCommand, LinkEvent};
use crate::connection::{Connection, ConnectionError, Welcome};
use crate::servers::events::{RequestError, ServerFrame, VoiceStatus};
use crate::servers::policy::{ConnectionStatus, Interruption};
use crate::voice::VoiceSession;

/// Requête envoyée dont on attend la réponse.
enum Pending {
    /// Requête du gestionnaire : la réponse lui revient.
    Caller(oneshot::Sender<Result<(), RequestError>>),
    /// `join_voice` vers ce canal.
    Join(ChannelId),
    /// Signalisation (offre, réponse SDP, départ) : seul un refus compte.
    Signal,
}

/// Connexion établie et ce qui en dépend.
struct Online<'a> {
    link: &'a mut Link,
    connection: Connection,
    me: UserId,
    leg: VoiceLeg,
    seat: Seat,
    pending: HashMap<RequestId, Pending>,
    /// Essais consécutifs de réouverture de la session vocale.
    voice_attempt: u32,
}

/// Fait vivre la connexion ; rend la cause de la coupure, ou `None` si
/// l'arrêt a été demandé.
pub(super) async fn run(link: &mut Link, connection: Connection) -> Option<Interruption> {
    link.pinned = Some(connection.certificate_fingerprint());
    let welcome = connection.welcome().clone();
    let me = welcome.user_id;
    let seat = welcome
        .server
        .voice_states
        .iter()
        .find(|state| state.user_id == me)
        .map(|state| state.channel_id);
    let mut online = Online {
        me,
        link,
        connection,
        leg: VoiceLeg::Idle,
        seat: Seat::new(seat),
        pending: HashMap::new(),
        voice_attempt: 0,
    };
    let outcome = match online.synchronize(welcome).await {
        Ok(()) => online.serve().await,
        Err(_) => Some(Interruption::Lost),
    };
    online.leg.replace(VoiceLeg::Idle).await;
    if outcome.is_none() {
        // Départ volontaire : le serveur retire aussi la présence vocale.
        let _ = online.connection.close().await;
    } else if let Some(channel) = online.link.desired_voice {
        online.emit_voice(VoiceStatus::Interrupted(channel));
    }
    outcome
}

impl Online<'_> {
    /// Annonce la connexion et l'état complet, puis revient dans le dernier
    /// canal vocal s'il existe encore (F08).
    async fn synchronize(&mut self, welcome: Welcome) -> Result<(), ConnectionError> {
        let fingerprint = self.connection.certificate_fingerprint();
        let rejoin = self.link.desired_voice;
        let exists =
            rejoin.is_some_and(|channel| {
                welcome.server.channels.iter().any(|known| {
                    known.id == channel && matches!(known.kind, ChannelKind::Voice { .. })
                })
            });
        self.link.emit(LinkEvent::Welcome {
            welcome: Box::new(welcome),
            fingerprint,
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
                _ = ping.tick() => self.keep_alive().await,
            };
            if let Err(interruption) = step {
                return Some(interruption);
            }
        }
    }

    /// Ping, ou coupure si le serveur se tait depuis trop longtemps.
    async fn keep_alive(&mut self) -> Result<(), Interruption> {
        if self.connection.idle_for() > self.link.shared.keepalive.timeout {
            tracing::info!(
                "{} muet : connexion jugée perdue",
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
            Route::Signal => self.signal(&message).await.map_err(lost),
            Route::Answer(..) | Route::Event => {
                self.track_seat(&message).await;
                self.link.emit(LinkEvent::Message(message));
                Ok(())
            }
        }
    }

    /// Suit notre place dans le vocal d'après la présence diffusée.
    async fn track_seat(&mut self, message: &ServerMessage) {
        if let ServerMessage::VoiceJoined {
            user_id,
            channel_id,
        } = message
            && *user_id == self.me
        {
            self.seat.joined(*channel_id);
        }
        if let ServerMessage::VoiceLeft { user_id, .. } = message
            && *user_id == self.me
            && self.seat.left()
        {
            self.removed_from_voice().await;
        }
    }

    /// Signalisation WebRTC : remise à la session ouverte, réponse renvoyée.
    async fn signal(&mut self, message: &ServerMessage) -> Result<(), ConnectionError> {
        let Some(session) = self.leg.session() else {
            return Ok(());
        };
        match session.handle_server_message(message).await {
            Ok(Some(reply)) => self.send_signal(reply).await,
            Ok(None) => Ok(()),
            Err(error) => {
                tracing::debug!("signalisation vocale refusée : {error}");
                Ok(())
            }
        }
    }

    /// Le serveur nous a retirés du vocal (canal supprimé…) : on n'y
    /// retourne pas.
    async fn removed_from_voice(&mut self) {
        if self.leg.channel().is_none() {
            return;
        }
        self.link.desired_voice = None;
        self.leg.replace(VoiceLeg::Idle).await;
        self.emit_voice(VoiceStatus::Left);
    }

    /// Réponse du serveur à une requête envoyée.
    async fn answered(
        &mut self,
        request_id: RequestId,
        result: Result<(), ErrorCode>,
    ) -> Result<(), ConnectionError> {
        match (self.pending.remove(&request_id), result) {
            (None, _) | (Some(Pending::Signal), Ok(())) => Ok(()),
            (Some(Pending::Caller(reply)), result) => {
                let _ = reply.send(result.map_err(RequestError::Rejected));
                Ok(())
            }
            (Some(Pending::Join(_)), Ok(())) => Ok(()),
            (Some(Pending::Join(channel)), Err(error)) => {
                self.join_refused(channel, error).await;
                Ok(())
            }
            (Some(Pending::Signal), Err(error)) => {
                tracing::debug!("signalisation vocale refusée : {error:?}");
                self.voice_lost().await;
                Ok(())
            }
        }
    }

    /// `join_voice` refusé : abandon si le canal n'est plus rejoignable,
    /// nouvel essai plus tard sinon.
    async fn join_refused(&mut self, channel: ChannelId, error: ErrorCode) {
        if self.leg.channel() != Some(channel) {
            return;
        }
        match error {
            // Passager : nouvel essai après une attente.
            ErrorCode::Internal => self.voice_lost().await,
            // Canal supprimé, devenu texte, droits… : abandon.
            ErrorCode::NotFound
            | ErrorCode::InvalidState
            | ErrorCode::Forbidden
            | ErrorCode::UnsupportedVersion { .. }
            | ErrorCode::MalformedMessage
            | ErrorCode::AuthRequired
            | ErrorCode::AlreadyAuthenticated
            | ErrorCode::AuthenticationFailed
            | ErrorCode::WrongPassword
            | ErrorCode::PasswordRequired
            | ErrorCode::NicknameTaken
            | ErrorCode::Banned { .. }
            | ErrorCode::ServerFull
            | ErrorCode::TooManyAttempts { .. }
            | ErrorCode::HandshakeTimeout
            | ErrorCode::InvalidAdminToken
            | ErrorCode::InvalidConfig { .. }
            | ErrorCode::ConfigConflict { .. }
            | ErrorCode::DeletionsNotAllowed
            | ErrorCode::ConfigTooLarge => {
                self.link.desired_voice = None;
                self.leg.replace(VoiceLeg::Idle).await;
                self.emit_voice(VoiceStatus::Refused(channel, error));
            }
        }
    }

    async fn on_command(&mut self, command: LinkCommand) -> Result<(), ConnectionError> {
        match command {
            LinkCommand::JoinVoice(channel) => {
                let live = matches!(&self.leg, VoiceLeg::Live(live) if live.channel == channel);
                self.link.desired_voice = Some(channel);
                if !live {
                    // Demande volontaire : repart de « Connexion au vocal… ».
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
                let request_id = self.connection.send(message).await?;
                self.pending.insert(request_id, Pending::Caller(reply));
            }
            // Traité par la boucle.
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
                    // Lecteur en retard : la trame est perdue.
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

    /// Session vocale perdue alors que la connexion vit : le canal voulu
    /// sera rejoint après une attente croissante.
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

    /// Rejoint `channel` avec une nouvelle session WebRTC.
    async fn join(&mut self, channel: ChannelId) -> Result<(), ConnectionError> {
        self.leg.replace(VoiceLeg::Idle).await;
        let local_ip = match self.connection.local_addr() {
            Ok(local) => local.ip(),
            Err(_) => return Err(ConnectionError::Closed),
        };
        let (session, offer) = match VoiceSession::start(local_ip).await {
            Ok(started) => started,
            Err(error) => {
                tracing::warn!("ouverture de la session vocale impossible : {error}");
                self.voice_lost().await;
                return Ok(());
            }
        };
        self.seat.will_move();
        let join = self
            .connection
            .send(ClientMessage::JoinVoice {
                channel_id: channel,
            })
            .await?;
        self.pending.insert(join, Pending::Join(channel));
        self.leg = VoiceLeg::Live(LiveSession::new(channel, session));
        self.send_signal(offer).await?;
        // Audio injoignable : le message reste affiché pendant les essais.
        if !is_unreachable(self.voice_attempt) {
            self.emit_voice(VoiceStatus::Joining(channel));
        }
        Ok(())
    }

    /// Trame à émettre : seulement si ce serveur porte le canal actif.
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
