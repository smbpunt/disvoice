//! Entries that are no longer allowed (F541, F542): after a change of right,
//! of role or of the switch of the server, or the end of a channel (F525).
//!
//! Only these count: someone who left, was banned or no longer sees the channel
//! is absent, and those who are left control their entries (F522).

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ErrorCode, PlaybackEntryId, Role, UserId};

use super::handle::Launched;
use crate::auth::login::RoleLookup;
use crate::moderation::UserDirectory;
use crate::net::{Context, internal};
use crate::rights::playback::may_launch;
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::StoreError;

/// Removes what its requester could no longer launch, the entries that play
/// included. Called once the change is written, and run in the turn of the
/// announcements, like a launch: an entry is either listed here, or launched
/// under the new right.
pub(crate) async fn stop_unallowed(context: &Context) -> Result<(), ErrorCode> {
    let read = async {
        let launched = context.playback.launched().await.map_err(internal)?;
        if launched.is_empty() {
            return Ok(HashSet::new());
        }
        let unallowed = context
            .database
            .call(move |store| unallowed(store, &launched))
            .await;
        unallowed.map_err(internal)?.map_err(internal)
    };
    let remove = async |entries: HashSet<PlaybackEntryId>| {
        if entries.is_empty() {
            return Ok(());
        }
        context.playback.remove(entries).await
    };
    context.announcements.in_turn(read, remove).await
}

/// Entries that their requester, connected or not, could not launch now. The
/// role is read in the database: someone who left keeps theirs, and an admin
/// demoted while away has lost it.
fn unallowed<S>(store: &S, launched: &[Launched]) -> Result<HashSet<PlaybackEntryId>, StoreError>
where
    S: UserDirectory + RoleLookup + SettingsStore + LayoutStore,
{
    let state = store.server_settings()?.playback.state;
    let layout = store.layout()?;
    let mut roles: HashMap<UserId, Role> = HashMap::new();
    let mut unallowed = HashSet::new();
    for entry in launched {
        let requester = entry.requester;
        let role = match roles.get(&requester) {
            Some(role) => *role,
            None => *roles.entry(requester).or_insert(role_of(store, requester)?),
        };
        let mut channels = layout.channels.iter();
        let channel = channels.find(|channel| channel.id == entry.deck.channel);
        let allowed = channel.is_some_and(|channel| may_launch(role, state, channel.kind).is_ok());
        if !allowed {
            unallowed.insert(entry.entry_id);
        }
    }
    Ok(unallowed)
}

fn role_of<S>(store: &S, user: UserId) -> Result<Role, StoreError>
where
    S: UserDirectory + RoleLookup,
{
    match store.user_by_id(user)? {
        Some(user) => store.role_of_key(&user.public_key),
        None => Ok(Role::Member),
    }
}
