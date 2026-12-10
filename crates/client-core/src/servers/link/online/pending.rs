//! Sent requests whose response the connection awaits: manager
//! requests (including `set_server_password`, F133), `join_voice`,
//! `set_self_voice` (F140) and voice signalling.

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, RequestId, ServerPassword};
use tokio::sync::oneshot;

use super::Online;
use crate::connection::ConnectionError;
use crate::servers::events::RequestError;

/// Sent request whose response is awaited.
pub(super) enum Pending {
    /// Manager request: the response goes back to it.
    Caller(oneshot::Sender<Result<(), RequestError>>),
    /// Manager's `set_server_password`: accepted, this password
    /// replaces the connection's (F133).
    PasswordSet {
        reply: oneshot::Sender<Result<(), RequestError>>,
        password: Option<ServerPassword>,
    },
    /// `join_voice` to this channel.
    Join(ChannelId),
    /// Signalling (offer, SDP answer, departure): only a refusal matters.
    Signal,
    /// `set_self_voice` (F140): a refusal (left voice in the meantime) has
    /// no consequence, the state starts again in the next `join_voice`.
    SelfVoice,
}

impl Pending {
    /// Wait for a manager request.
    pub(super) fn for_request(
        message: &ClientMessage,
        reply: oneshot::Sender<Result<(), RequestError>>,
    ) -> Self {
        if let ClientMessage::SetServerPassword { password } = message {
            Self::PasswordSet {
                reply,
                password: password.clone(),
            }
        } else {
            Self::Caller(reply)
        }
    }

    /// Does a server refusal make the voice session reopen? Yes for
    /// signalling; no for `set_self_voice`, refused only if we
    /// left voice in the meantime: logged, no consequence.
    fn refusal_reopens_voice(&self) -> bool {
        match self {
            Self::Signal => true,
            Self::SelfVoice | Self::Caller(_) | Self::PasswordSet { .. } | Self::Join(_) => false,
        }
    }
}

impl Online<'_> {
    /// Server response to a sent request.
    pub(super) async fn answered(
        &mut self,
        request_id: RequestId,
        result: Result<(), ErrorCode>,
    ) -> Result<(), ConnectionError> {
        match (self.pending.remove(&request_id), result) {
            (None, _) | (Some(Pending::Signal | Pending::SelfVoice), Ok(())) => Ok(()),
            (Some(Pending::Caller(reply)), result) => {
                let _ = reply.send(result.map_err(RequestError::Rejected));
                Ok(())
            }
            (Some(Pending::PasswordSet { reply, password }), result) => {
                if result.is_ok() {
                    self.link.password_set(password);
                }
                let _ = reply.send(result.map_err(RequestError::Rejected));
                Ok(())
            }
            (Some(Pending::Join(_)), Ok(())) => Ok(()),
            (Some(Pending::Join(channel)), Err(error)) => {
                self.join_refused(channel, error).await;
                Ok(())
            }
            (Some(pending @ (Pending::Signal | Pending::SelfVoice)), Err(error)) => {
                if pending.refusal_reopens_voice() {
                    tracing::debug!("voice signalling refused: {error:?}");
                    self.voice_lost().await;
                } else {
                    tracing::debug!("microphone/headset state refused: {error:?}");
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refused `set_self_voice` does not touch the voice session; a refused
    /// signalling reopens it.
    #[test]
    fn a_refused_self_voice_has_no_follow_up() {
        assert!(!Pending::SelfVoice.refusal_reopens_voice());
        assert!(Pending::Signal.refusal_reopens_voice());
    }
}
