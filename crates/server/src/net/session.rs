//! Life of a connection: TLS, then either file requests or WebSocket,
//! authentication and exchange of messages until closing.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientFrame, ClientMessage, ConfigRequest, ErrorCode, FileRequest, LinkPreviewRequest,
    PlaybackRequest, PriorityRequest, ServerMessage, SettingsRequest, Unreadable, UnreadableFrame,
    VideoRequest, VoiceLeaveReason,
};
use tokio::net::TcpStream;

use super::Context;
use super::dispatch::{Caller, dispatch};
use super::handshake::{self, Authenticated};
use super::http::{self, Admission, Endpoint, Routed};
use super::transport::{Incoming, Ws, receive, send};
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

/// Answer to a frame that cannot be read: its request is refused, for the
/// client not to wait for nothing (F624).
fn refusal_of(frame: UnreadableFrame) -> ServerMessage {
    ServerMessage::Error {
        request_id: frame.request_id,
        error: match frame.why {
            Unreadable::UnknownType => ErrorCode::UnsupportedRequest,
            Unreadable::Malformed => ErrorCode::MalformedMessage,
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
        // `[defaults]`, categories and channels of the file (F611).
        | ClientMessage::Settings(
            SettingsRequest::SetSetting { .. }
            | SettingsRequest::ResetSetting { .. }
            | SettingsRequest::ResetSettings { .. },
        )
        | ClientMessage::Ban { .. }
        | ClientMessage::Unban { .. }
        | ClientMessage::Roles(_)
        | ClientMessage::SetServerName { .. }
        | ClientMessage::Config(ConfigRequest::ApplyConfig { .. })
        // `[link_previews]` of the file (F398).
        | ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(_))
        // `priority_attenuation_percent` of the file (F438).
        | ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { .. })
        // Limits of the videos, in the file (F475).
        | ClientMessage::Video(VideoRequest::SetVideoLimits { .. }) => true,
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
        | ClientMessage::Theme(_)
        | ClientMessage::Settings(
            SettingsRequest::FetchSettings { .. } | SettingsRequest::ExplainAccess { .. },
        )
        | ClientMessage::Members(_) => false,
    }
}

/// Same question for the requests of protocol 6: their settings are in the
/// file (F252, F259).
fn file_request_touches_config(request: &FileRequest) -> bool {
    match request {
        FileRequest::SetStorageLimits(_) | FileRequest::SetGifLibrary { .. } => true,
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

/// Same question for the requests of protocol 14: the switch of the server is
/// in the file (F542).
fn playback_request_touches_config(request: &PlaybackRequest) -> bool {
    match request {
        PlaybackRequest::SetPlaybackEnabled { .. } => true,
        PlaybackRequest::StartPlayback { .. }
        | PlaybackRequest::SearchPlayback { .. }
        | PlaybackRequest::ControlPlayback { .. }
        | PlaybackRequest::MovePlaybackEntry { .. }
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
        serial: session.serial,
        local_ip,
    }
}

/// Anti-flooding: delays the frame if the session exceeds its pace. The logs
/// do not say whose it is: it may be invisible (F586).
async fn slow_down(throttle: &mut Throttle) {
    let wait = throttle.admit(Instant::now());
    if !wait.is_zero() {
        tracing::debug!("session slowed down by {} ms", wait.as_millis());
        tokio::time::sleep(wait).await;
    }
}

/// Loop of an authenticated session. Its arrival and its departure are logged
/// by `members::last_seen`, unless it is invisible (F586).
async fn serve(context: &Context, ws: &mut Ws, mut session: Authenticated, local_ip: IpAddr) {
    let caller = caller_of(&session, local_ip);
    let mut throttle = Throttle::new(ThrottlePolicy::SIGNALING, Instant::now());
    loop {
        tokio::select! {
            incoming = receive(ws) => {
                let reply = match incoming {
                    Incoming::Closed => break,
                    Incoming::Unreadable(frame) => {
                        slow_down(&mut throttle).await;
                        Some(refusal_of(frame))
                    }
                    Incoming::Frame(frame) => {
                        slow_down(&mut throttle).await;
                        Some(answer(context, caller, frame).await)
                    }
                };
                if let Some(reply) = reply && send(ws, &reply).await.is_err() {
                    break;
                }
            }
            outgoing = session.outbox.recv() => {
                let Some(message) = outgoing else { break };
                let last = matches!(message, ServerMessage::Disconnected { .. });
                if send(ws, &message).await.is_err() || last {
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
        // Not whose: it says they just left, perhaps invisible (F586).
        tracing::warn!("uploads of a closed session not erased: {error:?}");
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        CategoryName, ChannelAction, ChannelId, ChannelName, MessageBody, RoleIds, ServerName,
        SettingValue, SettingsRequest, SettingsScope,
    };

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
            ClientMessage::Settings(SettingsRequest::SetSetting {
                scope: SettingsScope::Server,
                value: SettingValue::Allowed {
                    action: ChannelAction::Share,
                    roles: RoleIds::default(),
                },
                confirmed: None,
            }),
        ];
        assert!(touching.iter().all(touches_config));
        let silent = [
            ClientMessage::Config(ConfigRequest::GetConfig),
            ClientMessage::Settings(SettingsRequest::FetchSettings {
                scope: SettingsScope::Server,
            }),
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
