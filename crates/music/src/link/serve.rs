//! Requests of the server, each answered when it is ready, in any order.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::{CompanionFailure, FromCompanion, ListedVideos, ToCompanion};
use disvoice_protocol::{
    CompanionOrder, PLAYBACK_PAGE_SIZE, PlaybackCount, PlaybackSearch, PlaylistId, RequestId,
    VideoId,
};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, timeout};

use super::backoff::Delays;
use super::connection::{Connection, LinkError};
use super::streams::{Outgoing, Streams};
use crate::extractor::{Extractor, Listing};
use crate::sounds::Sounds;

/// Longest time for an answer, wait for a place included.
const ANSWER_LIMIT: Duration = Duration::from_secs(60);

/// Requests in progress or waiting; beyond, they fail at once.
const MOST_REQUESTS: usize = 64;

/// Serves an accepted connection until it ends. The requests in progress are
/// then abandoned, which stops their `yt-dlp`; the pieces of music are kept
/// for a while, the server can come back for them (F549).
pub(super) async fn serve<E: Extractor>(
    connection: &mut Connection,
    sounds: &Arc<Sounds<E>>,
    delays: &Delays,
) -> Result<Infallible, LinkError> {
    let mut health = sounds.health();
    let mut streams = Streams::new(Arc::clone(sounds));
    let mut answers = JoinSet::new();
    let mut ping = interval(delays.ping);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let state = FromCompanion::Status(health.current());
    connection.send(&state).await?;
    loop {
        tokio::select! {
            order = connection.receive() => match order? {
                CompanionOrder::Known(message) => {
                    take(message, sounds.extractor(), &mut answers, &mut streams)?;
                }
                // A newer server does not wait for nothing (F622).
                CompanionOrder::UnknownRequest(request_id) => refuse(&mut answers, request_id),
            },
            outgoing = streams.next() => match outgoing {
                Outgoing::Text(message) => connection.send(&message).await?,
                Outgoing::Block(block) => connection.send_block(block).await?,
            },
            Some(answer) = answers.join_next() => match answer {
                Ok(answer) => for message in &answer {
                    connection.send(message).await?;
                },
                Err(error) => tracing::error!("request abandoned: {error}"),
            },
            () = health.changed() => {
                let state = FromCompanion::Status(health.current());
                connection.send(&state).await?;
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

/// Answer to a request: one message, or the parts of a playlist, in order.
type Answer = Vec<FromCompanion>;

/// Starts what the server asks.
fn take<E: Extractor>(
    message: ToCompanion,
    extractor: &Arc<E>,
    answers: &mut JoinSet<Answer>,
    streams: &mut Streams<E>,
) -> Result<(), LinkError> {
    let full = answers.len() >= MOST_REQUESTS;
    let extractor = Arc::clone(extractor);
    match message {
        ToCompanion::Describe { request_id, .. }
        | ToCompanion::Search { request_id, .. }
        | ToCompanion::List { request_id, .. }
            if full =>
        {
            refuse(answers, request_id);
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
        ToCompanion::Open { stream, video_id } => streams.open(stream, &video_id)?,
        ToCompanion::Read {
            stream,
            from,
            count,
        } => streams.read(stream, from, count),
        ToCompanion::Close { stream } => streams.close(stream),
        ToCompanion::Refused { reason } => return Err(LinkError::Refused(reason)),
        ToCompanion::Replaced => return Err(LinkError::Replaced),
        ToCompanion::Hello { .. } | ToCompanion::Accepted => return Err(LinkError::Unexpected),
    }
    Ok(())
}

/// Answers at once that nothing is done for this request.
fn refuse(answers: &mut JoinSet<Answer>, request_id: RequestId) {
    let refused = std::future::ready(Err(CompanionFailure::Internal));
    answers.spawn(answer(request_id, refused));
}

/// The server always gets an answer, in time.
async fn answer(
    request_id: RequestId,
    work: impl Future<Output = Result<Answer, CompanionFailure>>,
) -> Answer {
    timeout(ANSWER_LIMIT, work)
        .await
        .unwrap_or(Err(CompanionFailure::YoutubeUnavailable))
        .unwrap_or_else(|reason| vec![FromCompanion::Failed { request_id, reason }])
}

async fn describe<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    video: VideoId,
) -> Result<Answer, CompanionFailure> {
    let found = extractor.describe(&video).await?;
    Ok(vec![FromCompanion::Described {
        request_id,
        title: found.title,
        duration_ms: found.duration_ms,
    }])
}

async fn search<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    text: PlaybackSearch,
) -> Result<Answer, CompanionFailure> {
    let results = extractor.search(&text).await?;
    Ok(vec![FromCompanion::Found {
        request_id,
        results,
    }])
}

async fn list<E: Extractor>(
    extractor: Arc<E>,
    request_id: RequestId,
    playlist: PlaylistId,
    limit: PlaybackCount,
) -> Result<Answer, CompanionFailure> {
    let listing = extractor.list(&playlist, limit).await?;
    parts(request_id, listing)
}

/// The answer to `list`: as many messages as it takes, at least one, a page of
/// videos at most in each, or it would not fit in a frame.
fn parts(request_id: RequestId, listing: Listing) -> Result<Answer, CompanionFailure> {
    let Listing {
        title,
        videos,
        total,
    } = listing;
    let mut pages: Vec<_> = videos.chunks(PLAYBACK_PAGE_SIZE).collect();
    if pages.is_empty() {
        pages.push(&[]);
    }
    let last = pages.len() - 1;
    let part = |(rank, page): (usize, &&[_])| {
        let videos = ListedVideos::new(page.to_vec()).map_err(|_| CompanionFailure::Internal)?;
        Ok(FromCompanion::Listed {
            request_id,
            title: title.clone(),
            videos,
            total,
            last: rank == last,
        })
    };
    pages.iter().enumerate().map(part).collect()
}
