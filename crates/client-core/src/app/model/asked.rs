//! Answers to the requests answered to their sender alone
//! ([`Command::Ask`]), handed to what asked for them.

use disvoice_protocol::ServerMessage;

use super::super::command::{Asked, Command};
use super::AppModel;
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// Answer (or refusal) of a request sent by [`Command::Ask`].
    pub(crate) fn reply_arrived(
        &mut self,
        server: ServerId,
        asked: Asked,
        result: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        match asked {
            Asked::Gifs(ticket) => self.gifs_answered(server, ticket, result),
            Asked::Storage(ask) => self.storage_reply(server, ask, result),
            Asked::MyProfile(ticket) => self.my_profile_arrived(server, ticket, result),
        }
    }
}
