//! Where a member can be read, in memory (F602): in the channels alone, there
//! is no conversation here.

use std::collections::BTreeMap;

use disvoice_protocol::UserId;

use super::MemoryStore;
use crate::members::TraceReader;
use crate::rights::Traces;
use crate::storage::StoreError;

impl TraceReader for MemoryStore {
    fn traces_of(&self, user: UserId) -> Result<Traces, StoreError> {
        let own = self.messages.iter().filter(|m| m.author_id == user);
        let mut last = BTreeMap::new();
        for message in own {
            let known = last.entry(message.channel_id).or_insert(message.id);
            *known = message.id.max(*known);
        }
        Ok(Traces {
            messages: last.into_iter().collect(),
            ..Traces::default()
        })
    }
}
