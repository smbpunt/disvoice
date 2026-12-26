//! Life of a connection: TLS, then either file requests or WebSocket,
//! authentication and exchange of messages until closing.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientFrame, ClientMessage, ConfigRequest, ErrorCode, FileRequest, LinkPreviewRequest, MediaId,
    PlaybackRequest, PriorityRequest, ServerMessage, UserId, VideoRequest, VoiceLeaveReason,
};
use tokio::net::TcpStream;

use super::Context;
use super::dispatch::{Caller, dispatch};
use super::handshake::{self, Authenticated};
use super::http::{self, Admission, Endpoint, Routed};
use super::track_receipts::TrackReceipts;
use super::transport::{Incoming, SendError, Ws, ping, receive, send};
use crate::throttle::{Throttle, ThrottlePolicy};

/// Delay to establish TLS. The requests that follow have their own delays:
/// a transfer may last longer.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// Establishes TLS, then serves file requests until the connection closes
/// or upgrades to WebSocket (F229).
async fn open(
    context: &Arc<Context>,
    tcp: TcpStream,
    ip: IpAddr,
    admission: Admission,
) -> Option<(Ws, Endpoint)> {
    let accepting = tokio::time::timeout(OPEN_TIMEOUT, context.tls.accept(tcp));
    let tls = accepting.await.ok()?.ok()?;
    match http::route(tls, Arc::clone(context), ip, admission).await {
        Routed::WebSocket(ws, endpoint) => Some((*ws, endpoint)),
        Routed::Http => None,
    }
}

/// Handles a connection accepted by the listening loop. A blocked address
/// gets `refusal` on its WebSocket, `429` on a file request; the music
/// program, which has a limit of its own, is not concerned.
pub(crate) async fn handle(
    context: Arc<Context>,
    tcp: TcpStream,
    ip: IpAddr,
    refusal: Option<ErrorCode>,
) {
    // Read on the TCP connection: the address through which the client
    // reaches the server.
    let local_ip = match tcp.local_addr() {
        Ok(local) => local.ip(),
        Err(_) => context.network.bind_address,
    };
    let admission = match refusal {
        Some(_) => Admission::Blocked,
        None => Admission::Open,
    };
    let mut ws = match open(&context, tcp, ip, admission).await {
        Some((ws, Endpoint::Member)) => ws,
        Some((mut ws, Endpoint::Music)) => return crate::music::run(&context, &mut ws, ip).await,
        None => return,
    };
    match refusal {
        Some(error) => {
            let message = ServerMessage::Error {
                request_id: None,
                error,
            };
            let _ = send(&mut ws, &message).await;
        }
        None => {
            if let Some(authenticated) = handshake::run(&context, &mut ws, ip).await {
                serve(&context, &mut ws, authenticated, local_ip).await;
            }
        }
    }
    let _ = ws.close(None).await;
}

/// Handles a request and returns the response: `ack` or `error`. After an
/// `ack`, the mirror is notified if the request touches the configuration.
async fn answer(context: &Context, caller: Caller, frame: ClientFrame) -> ServerMessage {
    let request_id = frame.request_id;
    let changes_config = touches_config(&frame.message);
    match dispatch(context, caller, request_id, frame.message).await {
        Ok(()) => {
            if changes_config {
                context.mirror.notify();
            }
            ServerMessage::Ack { request_id }
        }
        Err(error) => ServerMessage::Error {
            request_id: Some(request_id),
            error,
        },
    }
}

/// Does the request, if it succeeds, change what the configuration
/// file describes (F80)? Exhaustive: a new message forces a decision.
fn touches_config(message: &ClientMessage) -> bool {
    match message {
        ClientMessage::RedeemAdminToken { .. }
        | ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetChannelShare { .. }
        | ClientMessage::SetChannelFormatting { .. }
        | ClientMessage::Ban { .. }
        | ClientMessage::Unban { .. }
        | ClientMessage::SetRole { .. }
        | ClientMessage::SetServerName { .. }
        | ClientMessage::Config(ConfigRequest::ApplyConfig { .. })
        // `[link_previews]` of the file (F398).
        | ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(_))
        // `priority_attenuation_percent` of the file (F438).
        | ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { .. })
        // `webcam` of a channel and limits of the videos, in the file (F475).
        | ClientMessage::Video(
            VideoRequest::SetChannelWebcam { .. } | VideoRequest::SetVideoLimits { .. },
        ) => true,
        ClientMessage::Files(request) => file_request_touches_config(request),
        ClientMessage::Playback(request) => playback_request_touches_config(request),
        // The password is not in the file (F78); kicking does not
        // ban; mic mutes are not in the file
        // (ongoing moderation); the rest touches neither settings,
        // admins, bans nor layout.
        ClientMessage::Auth(_)
        | ClientMessage::SetServerPassword { .. }
        | ClientMessage::Kick { .. }
        | ClientMessage::Config(ConfigRequest::GetConfig)
        | ClientMessage::Config(ConfigRequest::PlanConfig { .. })
        | ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SetSelfVoice { .. }
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. }
        | ClientMessage::SetSpeaking { .. }
        | ClientMessage::ServerMute { .. }
        | ClientMessage::MoveVoice { .. }
        | ClientMessage::RemoveFromVoice { .. }
        | ClientMessage::StartShare { .. }
        | ClientMessage::StopShare { .. }
        | ClientMessage::SendMessage { .. }
        | ClientMessage::EditMessage { .. }
        | ClientMessage::DeleteMessage { .. }
        | ClientMessage::FetchHistory { .. }
        | ClientMessage::MarkRead { .. }
        | ClientMessage::AddReaction { .. }
        | ClientMessage::RemoveReaction { .. }
        | ClientMessage::ClearReaction { .. }
        | ClientMessage::FetchReactors { .. }
        | ClientMessage::PinMessage { .. }
        | ClientMessage::UnpinMessage { .. }
        | ClientMessage::FetchPins { .. }
        | ClientMessage::SearchMessages { .. }
        | ClientMessage::Profile(_)
        | ClientMessage::Direct(_)
        | ClientMessage::LinkPreview(LinkPreviewRequest::RemoveLinkPreview { .. })
        | ClientMessage::LinkPreview(LinkPreviewRequest::GetLinkPreviewSettings)
        | ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { .. })
        | ClientMessage::Video(
            VideoRequest::UpdateShare { .. }
            | VideoRequest::StartWebcam
            | VideoRequest::StopWebcam { .. }
            | VideoRequest::SetVideoViews { .. },
        )
        // The theme of the server is not in the file (F512).
        | ClientMessage::Theme(_) => false,
    }
}

/// Same question for the requests of protocol 6: their settings are in the
/// file (F236, F252, F258, F259).
fn file_request_touches_config(request: &FileRequest) -> bool {
    match request {
        FileRequest::SetChannelFiles { .. }
        | FileRequest::SetChannelRetention { .. }
        | FileRequest::SetStorageLimits(_)
        | FileRequest::SetGifLibrary { .. } => true,
        FileRequest::BeginUpload(_)
        | FileRequest::CancelUpload { .. }
        | FileRequest::FetchGifs(_)
        | FileRequest::SendGif(_)
        | FileRequest::ImportGif(_)
        | FileRequest::RenameGif(_)
        | FileRequest::RemoveGif { .. }
        | FileRequest::FetchStorage
        | FileRequest::PlanCleanup { .. }
        | FileRequest::ApplyCleanup(_) => false,
    }
}

/// Same question for the requests of protocol 14: the right of a channel and
/// the switch of the server are in the file (F541, F542).
fn playback_request_touches_config(request: &PlaybackRequest) -> bool {
    match request {
        PlaybackRequest::SetChannelPlayback { .. } | PlaybackRequest::SetPlaybackEnabled { .. } => {
            true
        }
        PlaybackRequest::StartPlayback { .. }
        | PlaybackRequest::SearchPlayback { .. }
        | PlaybackRequest::ControlPlayback { .. }
        | PlaybackRequest::SetPlaybackVolume { .. }
        | PlaybackRequest::ClearPlaybackQueue { .. }
        | PlaybackRequest::StopPlayback { .. }
        | PlaybackRequest::WatchPlayback { .. }
        | PlaybackRequest::UnwatchPlayback { .. }
        | PlaybackRequest::ReportPlayback { .. }
        | PlaybackRequest::FetchPlayback { .. }
        | PlaybackRequest::GetPlaybackStatus => false,
    }
}

/// What the session knows about its user; the local address of the
/// TCP connection is the one through which the client reaches the server.
fn caller_of(session: &Authenticated, local_ip: IpAddr) -> Caller {
    Caller {
        user_id: session.user.user_id,
        role: session.user.role,
        history_floor: session.user.history_floor,
        serial: session.serial,
        local_ip,
    }
}

/// Anti-flooding: delays the frame if the session exceeds its pace.
async fn slow_down(throttle: &mut Throttle, user_id: UserId) {
    let wait = throttle.admit(Instant::now());
    if !wait.is_zero() {
        tracing::debug!("user {user_id} slowed down by {} ms", wait.as_millis());
        tokio::time::sleep(wait).await;
    }
}

/// Sends a message of the registry. After a `voice_track`, a ping tells when
/// the client has read it.
async fn deliver(
    ws: &mut Ws,
    receipts: &mut TrackReceipts,
    message: ServerMessage,
) -> Result<(), SendError> {
    send(ws, &message).await?;
    if let ServerMessage::VoiceTrack { mid, .. } = message {
        let payload = receipts.announced(mid).map_err(|error| {
            tracing::warn!("connection closed: {error}");
            SendError
        })?;
        ping(ws, payload).await?;
    }
    Ok(())
}

/// Tells the voice task which tracks this pong shows to be read.
async fn acknowledge(context: &Context, caller: Caller, read: Vec<MediaId>) {
    if !read.is_empty() {
        // Voice task stopped: the server is stopping.
        let _ = context.voice.tracks_read(caller.participant(), read).await;
    }
}

/// Next frame of the client: the one read before `welcome`, then those of
/// its connection.
async fn next_frame(ws: &mut Ws, early: &mut Option<Incoming>) -> Incoming {
    match early.take() {
        Some(frame) => frame,
        None => receive(ws).await,
    }
}

/// Loop of an authenticated session.
async fn serve(context: &Context, ws: &mut Ws, mut session: Authenticated, local_ip: IpAddr) {
    let user_id = session.user.user_id;
    let mut caller = caller_of(&session, local_ip);
    let mut throttle = Throttle::new(ThrottlePolicy::SIGNALING, Instant::now());
    let mut receipts = TrackReceipts::default();
    tracing::info!("{} connected (user {user_id})", session.user.nickname);
    loop {
        tokio::select! {
            incoming = next_frame(ws, &mut session.early) => {
                let reply = match incoming {
                    Incoming::Closed => break,
                    Incoming::Pong(payload) => {
                        acknowledge(context, caller, receipts.answered(&payload)).await;
                        None
                    }
                    Incoming::Malformed => {
                        slow_down(&mut throttle, user_id).await;
                        Some(ServerMessage::Error {
                            request_id: None,
                            error: ErrorCode::MalformedMessage,
                        })
                    }
                    Incoming::Frame(frame) => {
                        slow_down(&mut throttle, user_id).await;
                        Some(answer(context, caller, frame).await)
                    }
                };
                if let Some(reply) = reply && send(ws, &reply).await.is_err() {
                    break;
                }
            }
            outgoing = session.outbox.recv() => {
                let Some(message) = outgoing else { break };
                if let ServerMessage::RoleChanged { user_id: changed, role } = &message
                    && *changed == user_id
                {
                    caller.role = *role;
                }
                let last = matches!(message, ServerMessage::Disconnected { .. });
                if deliver(ws, &mut receipts, message).await.is_err() || last {
                    break;
                }
            }
        }
    }
    end(context, caller, &session).await;
}

/// End of a session: `voice_left` (`disconnected`) goes before
/// `user_disconnected`.
async fn end(context: &Context, caller: Caller, session: &Authenticated) {
    let _ = context
        .voice
        .disconnect(caller.participant(), VoiceLeaveReason::Disconnected)
        .await;
    let user_id = session.user.user_id;
    let _ = context.hub.leave(user_id, session.serial).await;
    // After `leave`: its token is gone, no transfer can start again.
    if let Err(error) = crate::files::end_session(context, caller.session()).await {
        tracing::warn!("uploads of user {user_id} not erased: {error:?}");
    }
    tracing::info!("{} disconnected (user {user_id})", session.user.nickname);
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{CategoryName, ChannelId, ChannelName, MessageBody, ServerName};

    use super::*;

    #[test]
    fn only_configuration_requests_signal_the_mirror() {
        let channel_id = ChannelId::new(1).unwrap();
        let touching = [
            ClientMessage::CreateCategory {
                name: CategoryName::new("Jeux").unwrap(),
            },
            ClientMessage::RenameChannel {
                channel_id,
                name: ChannelName::new("x").unwrap(),
            },
            ClientMessage::SetServerName {
                name: ServerName::new("S").unwrap(),
            },
            ClientMessage::Unban {
                public_key: disvoice_protocol::PublicKey::from_bytes([1; 32]),
            },
            ClientMessage::SetChannelShare {
                channel_id,
                share: disvoice_protocol::SharePolicy::Admins,
            },
        ];
        assert!(touching.iter().all(touches_config));
        let silent = [
            ClientMessage::Config(ConfigRequest::GetConfig),
            ClientMessage::LeaveVoice,
            ClientMessage::ServerMute {
                user_id: disvoice_protocol::UserId::new(2).unwrap(),
                state: disvoice_protocol::ServerMute::Muted,
            },
            ClientMessage::SendMessage {
                channel_id,
                content: disvoice_protocol::OutgoingContent::text(
                    MessageBody::new("bonjour").unwrap(),
                ),
                reply_to: None,
            },
        ];
        assert!(!silent.iter().any(touches_config));
    }
}
