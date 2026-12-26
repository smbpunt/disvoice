//! Requests of the server, each answered when it is ready, in any order.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::{CompanionFailure, FromCompanion, ToCompanion};
use disvoice_protocol::{PlaybackCount, PlaybackSearch, PlaylistId, RequestId, VideoId};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, timeout};

use super::backoff::Delays;
use super::connection::{Connection, LinkError};
use crate::extractor::Extractor;

/// Longest time for an answer, wait for a place included.
const ANSWER_LIMIT: Duration = Duration::from_secs(60);

/// Requests in progress or waiting; beyond, they fail at once.
const MOST_REQUESTS: usize = 64;

/// Serves an accepted connection until it ends. The requests in progress are
/// then abandoned, which stops their `yt-dlp`.
pub(super) async fn serve<E: Extractor>(
    connection: &mut Connection,
    extractor: &Arc<E>,
    delays: &Delays,
) -> Result<Infallible, LinkError> {
    let mut health = extractor.health();
    let mut answers = JoinSet::new();
    let mut ping = interval(delays.ping);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let state = health.borrow_and_update().clone();
    connection.send(&FromCompanion::Status(state)).await?;
    loop {
        tokio::select! {
            message = connection.receive() => {
                take(message?, extractor, &mut answers)?;
            }
            Some(answer) = answers.join_next() => match answer {
                Ok(answer) => connection.send(&answer).await?,
                Err(error) => tracing::error!("request abandoned: {error}"),
            },
            Ok(()) = health.changed() => {
                let state = health.borrow_and_update().clone();
                connection.send(&FromCompanion::Status(state)).await?;
            }
            _ = ping.tick() => {
                if connection.silence() >= delays.silence {
                    return Err(LinkError::Silent);
                }
                connection.ping().await?;
            }
        }
    }
}

/// Starts what the server asks.
fn take<E: Extractor>(
    message: ToCompanion,
    extractor: &Arc<E>,
    answers: &mut JoinSet<FromCompanion>,
) -> Result<(), LinkError> {
    let full = answers.len() >= MOST_REQUESTS;
    let extractor = Arc::clone(extractor);
    match message {
        ToCompanion::Describe { request_id, .. }
        | ToCompanion::Search { request_id, .. }
        | ToCompanion::List { request_id, .. }
            if full =>
        {
            let refused = std::future::ready(Err(CompanionFailure::Internal));
            answers.spawn(answer(request_id, refused));
        }
        ToCompanion::Describe {
            request_id: id,
            video_id,
        } => {
            answers.spawn(answer(id, describe(extractor, id, video_id)));
        }
        ToCompanion::Search {
            request_id: id,
            text,
        } => {
            answers.spawn(answer(id, search(extractor, id, text)));
        }
        ToCompanion::List {
            request_id: id,
            playlist_id,
            limit,
        } => {
            answers.spawn(answer(id, list(extractor, id, playlist_id, limit)));
        }
        // The sound comes with T221.
        ToCompanion::Open { stream, .. } => {
            let reason = CompanionFailure::Internal;
            answers.spawn(std::future::ready(FromCompanion::StreamFailed {
                stream,
                reason,
            }));
        }
        ToCompanion::Read { .. } | ToCompanion::Close { .. } => {}
        ToCompanion::Refused { reason } => return Err(LinkError::Refused(reason)),
        ToCompanion::Replaced => return Err(LinkError::Replaced),
        ToCompanion::Hello { .. } | ToCompanion::Accepted => return Err(LinkError::Unexpected),
    }
    Ok(())
}

/// The server always gets an answer, in time.
async fn answer(
    request_id: RequestId,
    work: impl Future<Output = Result<FromCompanion, CompanionFailure>>,
) -> FromCompanion {
    timeout(ANSWER_LIMIT, work)
        .await
        .unwrap_or(Err(CompanionFailure::YoutubeUnavailable))
        .unwrap_or_else(|reason| FromCompanion::Failed { request_id, reason })
}

async fn describe<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    video: VideoId,
) -> Result<FromCompanion, CompanionFailure> {
    let found = extractor.describe(&video).await?;
    Ok(FromCompanion::Described {
        request_id,
        title: found.title,
        duration_ms: found.duration_ms,
    })
}

async fn search<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    text: PlaybackSearch,
) -> Result<FromCompanion, CompanionFailure> {
    let results = extractor.search(&text).await?;
    Ok(FromCompanion::Found {
        request_id,
        results,
    })
}

async fn list<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    playlist: PlaylistId,
    limit: PlaybackCount,
) -> Result<FromCompanion, CompanionFailure> {
    let listing = extractor.list(&playlist, limit).await?;
    Ok(FromCompanion::Listed {
        request_id,
        videos: listing.videos,
        total: listing.total,
    })
}
