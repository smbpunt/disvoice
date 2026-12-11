//! A cleanup or a retention pass, from the database to the sessions: the
//! database first, the disk after (`files::collect`), then the broadcasts
//! (F256, F258). One message touched in a channel gives `message_edited`
//! or `message_deleted`; several give one `history_reset`. The unread
//! counts that change are sent again by `view_refreshed`. Once the database
//! changed, each broadcast is tried and a failure only logged: what left is
//! always reported.

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelId, CleanupCount, CleanupTarget, ErrorCode, ServerMessage};

use super::plan::batch_size;
use super::store::{self, CleanError, Job, Notice, Removed, Watcher};
use crate::hub::{ChatEvent, Scope};
use crate::net::{Context, internal};
use crate::provisioning::BACKUP_DIR;
use crate::rights::{self, ChannelPolicy};
use crate::server_info::LayoutStore;

impl From<CleanError> for ErrorCode {
    fn from(error: CleanError) -> Self {
        match error {
            CleanError::NotFound => ErrorCode::NotFound,
            CleanError::Backup(error) => internal(error),
            CleanError::Store(error) => internal(error),
        }
    }
}

/// What `target` would remove now, without touching anything.
pub(crate) async fn preview(
    context: &Context,
    target: CleanupTarget,
) -> Result<CleanupCount, ErrorCode> {
    let now = context.clock.now();
    let selection = context
        .database
        .call(move |db| {
            store::check_target(db, target)?;
            Ok::<_, CleanError>(store::preview(db, target, now)?)
        })
        .await
        .map_err(internal)??;
    Ok(selection.count)
}

/// Removes what `target` selects now and spreads it; returns what left.
pub(crate) async fn run(
    context: &Context,
    target: CleanupTarget,
) -> Result<CleanupCount, ErrorCode> {
    let watchers = watchers(context).await?;
    let now = context.clock.now();
    let backup_dir = context.data_dir.join(BACKUP_DIR);
    let removed = context
        .database
        .call(move |db| {
            let job = Job {
                target,
                now,
                watchers: &watchers,
                batch: batch_size(target),
            };
            store::clean(db, &job, &backup_dir)
        })
        .await
        .map_err(internal)??;
    spread(context, &removed).await;
    Ok(removed.count)
}

/// Online users and the channels whose chat they read.
async fn watchers(context: &Context) -> Result<Vec<Watcher>, ErrorCode> {
    let layout = context.database.call(|db| db.layout()).await;
    let layout = layout.map_err(internal)?.map_err(internal)?;
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let watcher = |session: &crate::hub::OnlineSession| {
        let viewer = session.viewer();
        let readable = layout
            .channels
            .iter()
            .filter(|c| rights::can_read_chat(viewer, ChannelPolicy::of(c)));
        Watcher {
            user: session.user.user_id,
            floor: viewer.history_floor,
            channels: readable.map(|c| c.id).collect(),
        }
    };
    Ok(sessions.iter().map(watcher).collect())
}

/// Erases the freed contents, broadcasts the changes, then sends the unread
/// counts that changed. Each failure is logged; the others go on.
async fn spread(context: &Context, removed: &Removed) {
    if removed.count.files > 0 {
        crate::files::collect(context).await;
    }
    for (channel, notice) in &removed.notices {
        if let Err(error) = announce(context, *channel, notice).await {
            tracing::warn!("cleanup of channel {channel} not announced: {error:?}");
        }
    }
    let users: BTreeSet<_> = removed.refreshed.iter().collect();
    for user in users {
        if let Err(error) = crate::view::refresh(context, *user).await {
            tracing::warn!("unread counts of user {user} not sent again: {error:?}");
        }
    }
}

async fn announce(context: &Context, channel: ChannelId, notice: &Notice) -> Result<(), ErrorCode> {
    let sent = match notice {
        Notice::Edited(message) => {
            let message = message.as_ref().clone();
            context.hub.broadcast_chat(ChatEvent::Edited, message).await
        }
        Notice::Deleted(id) => {
            let scope = Scope::Message { channel, id: *id };
            let message = ServerMessage::MessageDeleted {
                channel_id: channel,
                message_id: *id,
            };
            context.hub.broadcast(scope, message).await
        }
        Notice::Reset => {
            let message = ServerMessage::HistoryReset {
                channel_id: channel,
            };
            context.hub.broadcast(Scope::Chat(channel), message).await
        }
    };
    sent.map_err(internal)
}
