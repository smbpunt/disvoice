//! What a launch asks of YouTube: the title of a video, by its oEmbed (F515).
//! An address written here from a checked identifier, one host, no redirect,
//! under the protections of `outbound`. Neither the switch nor the domains of
//! the link previews count here (F381).

use std::sync::Arc;

use disvoice_protocol::{PlaybackFailure, PreviewTitle, VideoId};
use tokio::sync::Semaphore;

use crate::announce::OwnAddresses;
use crate::link_preview::youtube::{MAX_OEMBED_BYTES, OEMBED_HOST, title, video_request};
use crate::outbound::{Deadline, Outbound, OutboundError, Rules, Step};

/// Calls at the same time, for the whole server.
pub(super) const CALLS: usize = 4;

/// Why the title of a video is not known: a closed list, that holds neither
/// the video nor its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
enum Failed {
    /// The call itself.
    #[error(transparent)]
    Call(#[from] OutboundError),
    /// An answer that is no oEmbed, or without a title.
    #[error("unreadable answer")]
    Unreadable,
}

impl Failed {
    /// What the requester is told. The answers of the oEmbed: 401, its author
    /// refuses that it plays elsewhere; 403, private; 400 and 404, unknown.
    fn told(self) -> PlaybackFailure {
        match self {
            Failed::Call(OutboundError::Status(401)) => PlaybackFailure::NotPlayable,
            Failed::Call(OutboundError::Status(400 | 403 | 404)) => PlaybackFailure::NotFound,
            Failed::Call(_) | Failed::Unreadable => PlaybackFailure::YoutubeUnavailable,
        }
    }
}

/// The way to YouTube, cheap to clone: the clones share their calls.
#[derive(Clone)]
pub(crate) struct Youtube {
    outbound: Outbound,
    own: OwnAddresses,
    slots: Arc<Semaphore>,
}

impl Youtube {
    /// Goes through `outbound`, never to an address of the server itself.
    pub(crate) fn new(outbound: Outbound, own: OwnAddresses) -> Self {
        Self {
            outbound,
            own,
            slots: Arc::new(Semaphore::new(CALLS)),
        }
    }

    /// The title of `video`, cleaned and bounded. The wait for its turn is
    /// part of the time given to the call.
    pub(super) async fn title(&self, video: &VideoId) -> Result<PreviewTitle, PlaybackFailure> {
        self.ask(video).await.map_err(|failed| {
            tracing::info!("title of a video not obtained: {failed}");
            failed.told()
        })
    }

    async fn ask(&self, video: &VideoId) -> Result<PreviewTitle, Failed> {
        let request = video_request(video).ok_or(Failed::Unreadable)?;
        let deadline = Deadline::start();
        // Never closed.
        let slot = async {
            let slot = self.slots.acquire().await;
            slot.map_err(|_| OutboundError::Connection)
        };
        let _slot = deadline.run(slot).await?;
        let rules = Rules::new(|host| host != OEMBED_HOST, self.own.now());
        let opened = self.outbound.open(request.as_str(), &rules, deadline);
        let response = match opened.await?.send_once().await? {
            Step::Response(response) => response,
            Step::Redirect(_) => return Err(OutboundError::Redirects.into()),
        };
        let body = response.read_to_end(MAX_OEMBED_BYTES).await?;
        title(&body).ok_or(Failed::Unreadable)
    }
}

#[cfg(test)]
mod tests;
