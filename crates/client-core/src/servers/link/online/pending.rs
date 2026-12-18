//! Sent requests whose response the connection awaits: manager
//! requests (including `set_server_password`, F133), `join_voice`,
//! `set_self_voice` (F140), `set_status` (F284) and voice signalling.

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, FileRequest, RequestId, ServerMessage, ServerPassword,
    Status, UploadId,
};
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
    /// `set_status` (F284) to this status: refused, it is forgotten as
    /// announced, and the next change or connection sends the status of
    /// the moment again.
    Status(Status),
    /// `begin_upload`: answered by `upload_ready` with its upload, or
    /// refused; its `ack` alone settles nothing.
    Upload(oneshot::Sender<Result<UploadId, RequestError>>),
    /// Request answered to its sender alone (`storage`, `cleanup_plan`,
    /// `cleanup_applied`, `gifs`): settled by that answer or by a refusal,
    /// whichever of the answer and the `ack` comes first.
    Reply(oneshot::Sender<Result<ServerMessage, RequestError>>),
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
            Self::SelfVoice
            | Self::Status(_)
            | Self::Caller(_)
            | Self::PasswordSet { .. }
            | Self::Join(_)
            | Self::Upload(_)
            | Self::Reply(_) => false,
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
        let Some(pending) = self.pending.remove(&request_id) else {
            return Ok(());
        };
        match (pending, result) {
            (Pending::Caller(reply), result) => {
                let _ = reply.send(result.map_err(RequestError::Rejected));
            }
            (Pending::PasswordSet { reply, password }, result) => {
                if result.is_ok() {
                    self.link.password_set(password);
                }
                let _ = reply.send(result.map_err(RequestError::Rejected));
            }
            (Pending::Upload(reply), Ok(())) => {
                // `upload_ready` still to come.
                self.pending.insert(request_id, Pending::Upload(reply));
            }
            (Pending::Reply(reply), Ok(())) => {
                // Its answer still to come.
                self.pending.insert(request_id, Pending::Reply(reply));
            }
            (Pending::Upload(reply), Err(error)) => {
                let _ = reply.send(Err(RequestError::Rejected(error)));
            }
            (Pending::Reply(reply), Err(error)) => {
                let _ = reply.send(Err(RequestError::Rejected(error)));
            }
            (
                Pending::Join(_) | Pending::Signal | Pending::SelfVoice | Pending::Status(_),
                Ok(()),
            ) => {}
            (Pending::Join(channel), Err(error)) => self.join_refused(channel, error).await,
            (pending @ (Pending::Signal | Pending::SelfVoice), Err(error)) => {
                self.voice_refused(&pending, error).await;
            }
            (Pending::Status(status), Err(error)) => self.status_refused(status, error),
        }
        Ok(())
    }

    /// Voice signalling or `set_self_voice` refused.
    async fn voice_refused(&mut self, pending: &Pending, error: ErrorCode) {
        if pending.refusal_reopens_voice() {
            tracing::debug!("voice signalling refused: {error:?}");
            self.voice_lost().await;
        } else {
            tracing::debug!("microphone/headset state refused: {error:?}");
        }
    }
}

impl Online<'_> {
    /// `upload_ready` of one of our `begin_upload`; a grant nobody awaits
    /// any more (its send cancelled or stopped) is cancelled at once.
    pub(super) async fn upload_ready(
        &mut self,
        request_id: RequestId,
        upload: UploadId,
    ) -> Result<(), ConnectionError> {
        match self.pending.remove(&request_id) {
            Some(Pending::Upload(reply)) => {
                if reply.send(Ok(upload)).is_err() {
                    let cancel = FileRequest::CancelUpload { upload_id: upload };
                    // Its answer awaits no one.
                    self.connection.send(ClientMessage::Files(cancel)).await?;
                }
            }
            // Not a `begin_upload`: left where it was.
            Some(other) => {
                self.pending.insert(request_id, other);
            }
            None => {}
        }
        Ok(())
    }
}

impl Online<'_> {
    /// Answer to one of our requests answered to their sender alone; an
    /// answer nobody awaits any more is dropped.
    pub(super) fn replied(&mut self, request_id: RequestId, message: ServerMessage) {
        match self.pending.remove(&request_id) {
            Some(Pending::Reply(reply)) => {
                let _ = reply.send(Ok(message));
            }
            // Not a request of that kind: left where it was.
            Some(other) => {
                self.pending.insert(request_id, other);
            }
            None => {}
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
