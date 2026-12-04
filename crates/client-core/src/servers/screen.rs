//! Ce que le gestionnaire offre à la chaîne de partage d'écran, tenue par
//! l'application : l'adresse locale où ouvrir la session `screen` et
//! l'envoi de ses offres SDP (F117).

use std::net::IpAddr;

use disvoice_protocol::{ClientMessage, MediaSession, RequestId};
use tokio::sync::oneshot;

use super::link::LinkCommand;
use super::{RequestError, ServerId, ServerManager};

impl ServerManager {
    /// Adresse locale de la connexion à un serveur, une fois connecté : les
    /// sessions WebRTC s'y ouvrent (session `screen` du partage).
    pub(crate) fn local_ip(&self, id: ServerId) -> Option<IpAddr> {
        self.servers.get(&id)?.local_ip
    }

    /// Envoie une offre SDP de la session `screen` (partage d'écran, F117)
    /// et rend l'identifiant de sa requête, à donner à
    /// [`crate::media::ScreenShare::offer_sent`]. Sa réponse n'est pas
    /// attendue ici : l'`ack`, l'`error` et la `sdp_answer` arrivent par
    /// [`Self::next_event`], pour la chaîne de partage. Tout autre message
    /// est refusé (`Reserved`).
    pub(crate) async fn screen_offer(
        &self,
        id: ServerId,
        message: ClientMessage,
    ) -> Result<RequestId, RequestError> {
        if !matches!(
            message,
            ClientMessage::SdpOffer {
                session: MediaSession::Screen,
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
