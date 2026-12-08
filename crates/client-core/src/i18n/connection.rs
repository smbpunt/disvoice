//! État des connexions, refus du serveur et échecs des requêtes (F188) :
//! les codes du serveur et du gestionnaire, traduits par le client.

use disvoice_protocol::ErrorCode;

use super::{Lang, en, fr};
use crate::app::TimeZoneChoice;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, StopReason};

/// Texte sur une connexion ; le fuseau sert aux fins de bannissement.
#[derive(Debug, Clone)]
pub enum ConnectionText {
    /// État d'un serveur de la liste, en quelques mots ; un pseudo refusé
    /// y ajoute la marche à suivre après un import d'identité (F03, F04).
    Status(ConnectionStatus, TimeZoneChoice),
    /// Pourquoi la connexion est arrêtée.
    Stopped(StopReason, TimeZoneChoice),
    /// Pourquoi la connexion est à refaire.
    Retry(RetryCause),
    /// Refus du serveur, à la connexion ou à une requête.
    Refusal(ErrorCode, TimeZoneChoice),
    /// Échec d'une requête passée par le gestionnaire.
    Request(RequestError, TimeZoneChoice),
}

impl ConnectionText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::connection::text(self),
            Lang::En => en::connection::text(self),
        }
    }
}
