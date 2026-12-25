//! What a share and a webcam have in common once they go out: the hub their
//! images go through, one encoding thread per version, and the session they go
//! to.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_protocol::{VideoKind, VideoVersion, WantedVersions};
use tokio::sync::watch;

use super::hub::Hub;
use super::video::VideoWorker;
use super::{SendState, spawn};
use crate::media::pacing::Terms;
use crate::media::pacing::split::VideoDemand;
use crate::media::{LatestFrame, MediaError, VideoCodecs};
use crate::voice::screen_transport::{Bell, MediaOutlet};

/// An encoded version, as seen from the outside.
struct Version {
    version: VideoVersion,
    /// Its key frames are too big for the ceiling, even at the lowest.
    blocked: Arc<AtomicBool>,
}

/// Outgoing video, whatever its source. Dropped without [`Self::finish`] (or
/// half built), it stops its threads anyway, without waiting for them.
pub(crate) struct Outgoing {
    kind: VideoKind,
    pub(super) hub: Arc<Hub>,
    pub(super) codecs: Arc<dyn VideoCodecs>,
    terms: Terms,
    /// Versions someone receives, last list of the server.
    wanted: WantedVersions,
    /// Session it goes to; `None` while it is lost.
    outlet: Option<MediaOutlet>,
    versions: [Version; 2],
    threads: Vec<JoinHandle<()>>,
}

impl Outgoing {
    /// Encoding threads of a video without a source yet, as if it had been
    /// going on for `age`. Nothing goes out before [`Self::plug`]. If a thread
    /// does not start, those already launched stop.
    pub(super) fn start(
        kind: VideoKind,
        codecs: Arc<dyn VideoCodecs>,
        terms: Terms,
        wanted: WantedVersions,
        age: Duration,
    ) -> Result<Self, MediaError> {
        let versions = [VideoVersion::Full, VideoVersion::Light].map(|version| Version {
            version,
            blocked: Arc::default(),
        });
        let mut outgoing = Self {
            kind,
            hub: Arc::new(Hub::new(terms, age)),
            codecs,
            terms,
            wanted,
            outlet: None,
            versions,
            threads: Vec::new(),
        };
        outgoing.spawn_threads()?;
        Ok(outgoing)
    }

    fn spawn_threads(&mut self) -> Result<(), MediaError> {
        for Version { version, blocked } in &self.versions {
            let worker = VideoWorker::new(
                *version,
                Arc::clone(&self.hub),
                Arc::clone(&self.codecs),
                Arc::clone(blocked),
                &self.terms,
            );
            let name = match (self.kind, version) {
                (VideoKind::Share, VideoVersion::Full) => "disvoice-share-video",
                (VideoKind::Share, VideoVersion::Light) => "disvoice-share-light",
                (VideoKind::Webcam, VideoVersion::Full) => "disvoice-webcam-video",
                (VideoKind::Webcam, VideoVersion::Light) => "disvoice-webcam-light",
            };
            self.threads.push(spawn(name, move || worker.run())?);
        }
        Ok(())
    }

    /// One more thread, stopped with the others.
    pub(super) fn add_thread(&mut self, thread: JoinHandle<()>) {
        self.threads.push(thread);
    }

    /// Share or webcam.
    pub(crate) fn kind(&self) -> VideoKind {
        self.kind
    }

    /// Session the video goes to from now on: it starts again from a key
    /// frame there.
    pub(crate) fn plug(&mut self, outlet: MediaOutlet) {
        outlet.signals().want(&self.wanted);
        self.hub.plug(Some(outlet.clone()));
        self.outlet = Some(outlet);
    }

    /// The session is lost: the capture goes on, nothing is encoded (F476).
    pub(crate) fn unplug(&mut self) {
        self.hub.plug(None);
        self.outlet = None;
    }

    /// Rung by the session, to wake the encoding threads.
    pub(crate) fn bell(&self) -> &Arc<Bell> {
        self.hub.bell()
    }

    /// Terms that come with the next source.
    pub(super) fn expect_terms(&mut self, terms: Terms) {
        self.terms = terms;
    }

    /// Quality chosen or limits of the server, from now on: the next image
    /// follows them.
    pub(super) fn set_terms(&mut self, terms: Terms) {
        self.terms = terms;
        self.hub.set_terms(terms);
    }

    /// Versions someone receives from now on (`video_versions_wanted`): what
    /// is no longer in the list stops being encoded and sent.
    pub(crate) fn want(&mut self, wanted: WantedVersions) {
        if let Some(outlet) = &self.outlet {
            outlet.signals().want(&wanted);
        }
        self.wanted = wanted;
    }

    /// Versions someone receives, as last told.
    pub(crate) fn wanted(&self) -> &WantedVersions {
        &self.wanted
    }

    /// What the link must carry for all that is wanted.
    pub(crate) fn demand(&self) -> VideoDemand {
        self.terms.demand(&self.wanted)
    }

    /// Last image that goes out, as captured here (F459).
    pub(crate) fn shown(&self) -> LatestFrame {
        self.hub.shown()
    }

    /// End of the source: becomes `true` when it stops by itself.
    pub(crate) fn ended(&self) -> watch::Receiver<bool> {
        self.hub.ended()
    }

    /// State of the video. Nothing is too large while nobody receives it: no
    /// key frame is made to be judged again.
    pub(crate) fn state(&self) -> SendState {
        let blocked = self.versions.iter().any(|Version { version, blocked }| {
            self.wanted.as_slice().contains(version) && blocked.load(Ordering::Relaxed)
        });
        if blocked {
            SendState::TooLargeForCap
        } else {
            SendState::Sending
        }
    }

    /// Stops the threads and drops `sources`, whose captures stop, and waits
    /// for all of it without blocking the calling task.
    pub(super) async fn finish(&mut self, sources: impl Send + 'static) {
        self.hub.close();
        let threads = std::mem::take(&mut self.threads);
        let joined = tokio::task::spawn_blocking(move || {
            // Dropping the sources stops the system capture.
            drop(sources);
            for thread in threads {
                let _ = thread.join();
            }
        })
        .await;
        if joined.is_err() {
            tracing::warn!("stopping the video threads interrupted");
        }
    }
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        // The threads see it at once, or after an image being encoded.
        self.hub.close();
    }
}
