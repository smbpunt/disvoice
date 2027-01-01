//! A cleanup or a retention pass, from the database to the sessions: the
//! database first, the disk after (`files::collect`), then the broadcasts
//! (F256, F258, F368, F370). A retention or a purge of the direct messages
//! runs one page per call to the database, with a pause between two. One
//! message touched in a channel gives `message_edited` or
//! `message_deleted`; several give one `history_reset`. At the end, every
//! session that reads a channel where messages left gets its unread
//! counts again by `view_refreshed`. Once the database changed, each
//! broadcast is tried and a failure only logged: what left is always
//! reported.

use std::path::PathBuf;

use disvoice_protocol::{
    ChannelId, CleanupCount, CleanupTarget, ErrorCode, KeepChange, ServerMessage, UserId,
};

use super::plan::{self, BATCH_PAUSE, batch_size};
use super::store::{self, CleanError, Job, Notice, Progress, Removed};
use crate::chat::{self, About};
use crate::hub::ChatEvent;
use crate::net::{Context, internal};
use crate::provisioning::BACKUP_DIR;
use crate::rights::{self, Action, ChannelPolicy, Denied, Powers, authorize};
use crate::server_info::LayoutStore;
use crate::storage::SqliteStore;

impl From<CleanError> for ErrorCode {
    fn from(error: CleanError) -> Self {
        match error {
            CleanError::NotFound => ErrorCode::NotFound,
            CleanError::Forbidden(denied) => denied.into(),
            CleanError::Backup(error) => internal(error),
            CleanError::Store(error) => internal(error),
        }
    }
}

/// Who removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cleaner {
    /// The server itself, by the retentions it was given.
    Server,
    /// This admin, as long as they are one: judged in each job that removes.
    Admin(UserId),
}

impl Cleaner {
    fn require(self, db: &SqliteStore) -> Result<(), CleanError> {
        match self {
            Cleaner::Server => Ok(()),
            Cleaner::Admin(user) => Ok(manages_storage(db.powers_now(user)?)?),
        }
    }
}

/// Right over the storage: to see it, to clean it, to set its limits.
pub(super) fn manages_storage(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageStorage)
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

/// What would leave now the channels kept for less time, all together (F614):
/// one call to the database for each, so that a change of the whole server does
/// not hold it. A channel deleted meanwhile counts for nothing.
pub(crate) async fn leaving(
    context: &Context,
    shortened: &[KeepChange],
) -> Result<CleanupCount, ErrorCode> {
    let mut total = CleanupCount::default();
    for change in shortened {
        let target = CleanupTarget::Retention {
            channel_id: change.channel_id,
            keep_files: change.after.keep_files,
            keep_messages: change.after.keep_messages,
        };
        match preview(context, target).await {
            Ok(count) => plan::add(&mut total, count),
            Err(ErrorCode::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(total)
}

/// Removes what `target` selects now for `cleaner` and spreads it; returns
/// what left.
pub(crate) async fn run(
    context: &Context,
    target: CleanupTarget,
    cleaner: Cleaner,
) -> Result<CleanupCount, ErrorCode> {
    let job = Job {
        target,
        now: context.clock.now(),
        batch: batch_size(target),
    };
    let backup_dir = context.data_dir.join(BACKUP_DIR);
    let removed = match job.batch {
        None => {
            let clean = move |db: &mut SqliteStore| {
                cleaner.require(db)?;
                store::clean(db, &job, &backup_dir)
            };
            context.run(clean).await?
        }
        Some(_) => by_pages(context, job, backup_dir, cleaner).await?,
    };
    spread(context, &removed).await;
    Ok(removed.count)
}

/// Runs `job` one page per call to the database, with a pause between two,
/// so that the sessions are served during a long pass (T117). A failure
/// after a committed page, or the right lost since, stops there: what left is
/// still spread.
async fn by_pages(
    context: &Context,
    job: Job,
    backup_dir: PathBuf,
    cleaner: Cleaner,
) -> Result<Removed, ErrorCode> {
    let first = job.clone();
    let begin = move |db: &mut SqliteStore| {
        cleaner.require(db)?;
        store::begin(db, &first, &backup_dir)
    };
    context.run(begin).await?;
    let mut progress = Progress::new(&job);
    loop {
        let (page, job) = (progress.page(), job.clone());
        let step = move |db: &mut SqliteStore| {
            cleaner.require(db)?;
            Ok::<_, CleanError>(store::step(db, &job, page))
        };
        let done = match context.run(step).await {
            Ok(done) => done,
            Err(error) if progress.started() => {
                tracing::warn!("cleanup stopped midway: {error:?}");
                break;
            }
            Err(error) => return Err(error),
        };
        if !progress.absorb(done).map_err(internal)? {
            break;
        }
        tokio::time::sleep(BATCH_PAUSE).await;
    }
    Ok(progress.finish())
}

/// Sends `view_refreshed` to every online user who reads a channel of the
/// layout in `emptied`, read now: whoever connected during the pass is
/// included. A conversation is no channel of the layout: nobody is
/// refreshed for it (the client reloads the conversation).
async fn refresh_readers(context: &Context, removed: &Removed) -> Result<(), ErrorCode> {
    if removed.emptied.is_empty() {
        return Ok(());
    }
    let channels = context.database.call(|db| db.channels_now()).await;
    let channels = channels.map_err(internal)?.map_err(internal)?;
    let emptied = removed.emptied.iter();
    let emptied: Vec<_> = emptied.filter_map(|id| channels.policy(*id)).collect();
    let sessions = context.hub.sessions().await.map_err(internal)?;
    for session in sessions {
        let viewer = session.viewer();
        let reads = |policy: &ChannelPolicy| rights::can_read_chat(viewer, *policy);
        if !emptied.iter().any(reads) {
            continue;
        }
        let user = session.user.user_id;
        if let Err(error) = crate::view::refresh(context, user).await {
            tracing::warn!("unread counts of user {user} not sent again: {error:?}");
        }
    }
    Ok(())
}

/// Erases the freed contents, broadcasts the changes, then sends the unread
/// counts that changed. Each failure is logged; the others go on.
async fn spread(context: &Context, removed: &Removed) {
    // A deleted message may have taken the pictures of its preview with it
    // (F389), which `count` does not tell: any deletion collects.
    if removed.count.files > 0 || !removed.emptied.is_empty() {
        crate::files::collect(context).await;
    }
    for (channel, notice) in &removed.notices {
        if let Err(error) = announce(context, *channel, notice).await {
            // The place is not named: it may be a conversation (F330).
            tracing::warn!("cleanup not announced to a place: {error:?}");
        }
    }
    if let Err(error) = refresh_readers(context, removed).await {
        tracing::warn!("unread counts not sent again after a cleanup: {error:?}");
    }
}

async fn announce(context: &Context, channel: ChannelId, notice: &Notice) -> Result<(), ErrorCode> {
    match notice {
        Notice::Edited(message) => {
            let message = message.as_ref().clone();
            chat::broadcast_chat(context, ChatEvent::Edited, message).await
        }
        Notice::Deleted(id) => {
            let message = ServerMessage::MessageDeleted {
                channel_id: channel,
                message_id: *id,
            };
            chat::broadcast(context, channel, About::Message(*id), message).await
        }
        Notice::Reset(newest) => {
            let message = ServerMessage::HistoryReset {
                channel_id: channel,
            };
            chat::broadcast(context, channel, About::Through(*newest), message).await
        }
    }
}
