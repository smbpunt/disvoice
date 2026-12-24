//! What the manager offers to the screen share chain, held by
//! the application: the local address where to open the `screen` session and
//! the sending of its SDP offers (F117).

use std::net::IpAddr;

use disvoice_protocol::{ClientMessage, OfferSession, RequestId};
use tokio::sync::oneshot;

use super::link::LinkCommand;
use super::{RequestError, ServerId, ServerManager};

impl ServerManager {
    /// Local address of the connection to a server, once connected: the
    /// WebRTC sessions open there (`screen` session of the share).
    pub(crate) fn local_ip(&self, id: ServerId) -> Option<IpAddr> {
        self.servers.get(&id)?.local_ip
    }

    /// Sends an SDP offer of the `screen` session (screen share, F117)
    /// and returns its request identifier, to give to
    /// [`crate::media::ScreenShare::offer_sent`]. Its response is not
    /// awaited here: the `ack`, the `error` and the `sdp_answer` arrive through
    /// [`Self::next_event`], for the share chain.
    /// Any other message is refused (`Reserved`).
    pub(crate) async fn screen_offer(
        &self,
        id: ServerId,
        message: ClientMessage,
    ) -> Result<RequestId, RequestError> {
        if !matches!(
            message,
            ClientMessage::SdpOffer {
                session: OfferSession::Screen { .. },
                ..
            }
        ) {
            return Err(RequestError::Reserved);
        }
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let (sent, request) = oneshot::channel();
        if !entry.link.send(LinkCommand::Signal { message, sent }) {
            return Err(RequestError::NotConnected);
        }
        request.await.unwrap_or(Err(RequestError::NotConnected))
    }
}
