//! How well someone knows another member, asked of the database (F602): what
//! is read of them is there, and who sits in voice comes from the registry.
//! The decision is that of `rights::acquaintance`.

use disvoice_protocol::UserId;

use crate::chat::{ChannelLookup, ChatPlace, policy_for};
use crate::rights::{Acquaintance, Company, Met, Powers, Traces, Viewer, acquaintance};
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// Where the members can be read.
pub(crate) trait TraceReader {
    /// Where this member can be read, and by whom in the conversations.
    fn traces_of(&self, user: UserId) -> Result<Traces, StoreError>;
}

/// Who asks about the others.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'a> {
    /// Who.
    pub(crate) user: UserId,
    /// What they see.
    pub(crate) viewer: Viewer,
    /// Whom they see in voice.
    pub(crate) company: &'a Company,
}

/// What `reader` learns of `target` at this very moment; someone unknown is a
/// stranger.
pub(crate) fn acquaintance_now<S>(
    store: &S,
    reader: Reader<'_>,
    target: UserId,
) -> Result<Acquaintance, StoreError>
where
    S: RolesReader + ChannelLookup + TraceReader,
{
    let Some(rank) = store.roles_now()?.powers_of(target) else {
        return Ok(Acquaintance::Stranger);
    };
    let met = reader.company.meets(target);
    let known = judge(reader, (target, rank), met);
    if known.is_named() {
        return Ok(known);
    }
    // Looked for only if nothing else tells: it costs the most.
    let read = is_read(store, reader, target)?;
    Ok(judge(reader, (target, rank), Met { read, ..met }))
}

fn judge(reader: Reader<'_>, target: (UserId, Powers), met: Met) -> Acquaintance {
    acquaintance((reader.user, reader.viewer.powers), target, met)
}

fn is_read<S>(store: &S, reader: Reader<'_>, target: UserId) -> Result<bool, StoreError>
where
    S: ChannelLookup + TraceReader,
{
    let traces = store.traces_of(target)?;
    let mut policies = Vec::new();
    for (channel, _) in &traces.messages {
        if let Some(ChatPlace::Channel(_)) = store.chat_place(*channel)? {
            policies.push((*channel, policy_for(store, *channel, reader.user)?));
        }
    }
    Ok(traces.are_read_by((reader.user, reader.viewer), |channel| {
        let mut known = policies.iter();
        known.find(|(known, _)| *known == channel)?.1
    }))
}
