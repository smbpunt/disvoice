//! A conversation as its participant sees it, in pure logic: the stored
//! row becomes the protocol `Conversation`, validated.

use disvoice_protocol::{
    Conversation, ConversationParts, ConversationState, Participants, ValidationError,
};

use super::store::ConversationRow;
use crate::rights::direct;

/// The conversation of `row` for its reader: the quoted message of the last
/// message is chosen for them (F213, F320).
pub(crate) fn conversation(row: ConversationRow) -> Result<Conversation, ValidationError> {
    let seat = row.seat;
    Conversation::new(ConversationParts {
        channel_id: row.channel,
        kind: row.kind,
        name: row.name,
        manager: row.manager,
        participants: Participants::new(row.participants)?,
        // Provisional (T120): a direct message whose other member is banned
        // is `read_only` from T124.
        state: ConversationState::Open,
        created_at: row.created_at,
        activity_at: row.activity_at,
        last_message: row
            .last_message
            .map(|message| direct::message_for(seat, message)),
        unread: row.unread,
    })
}
