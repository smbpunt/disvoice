//! Sound of a video: its description, unless it has just been asked, then its
//! download from it. YouTube refuses a quarter of the links it gives, and a
//! new one works (T203): a refused link is asked again, with JavaScript as the
//! last resort.

use disvoice_protocol::VideoId;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};

use super::arguments::Job;
use super::health::Asked;
use super::known::Known;
use super::reason::{self, Reason};
use super::request::heard;
use super::stream::{StreamLimits, stream};
use super::{YtDlp, place};
use crate::extractor::SoundPart;
use crate::settings::Engine;

impl YtDlp {
    /// Downloads the sound of `video` into `parts`, in several tries if need
    /// be.
    pub(super) async fn download(
        &self,
        video: &VideoId,
        parts: &mpsc::Sender<SoundPart>,
    ) -> Result<(), Reason> {
        let limits = self.settings.limits;
        // Until YouTube answers after a refusal, the description is asked
        // again: it is short, and the others wait for what it says (F564).
        let mut known = if self.settings.gate.is_open() {
            self.state().memory.take(video, Instant::now())
        } else {
            None
        };
        let mut result = Err(Reason::LinkRefused);
        for _ in 0..limits.tries {
            result = self.try_sound(video, known.take(), None, parts).await;
            if result != Err(Reason::LinkRefused) {
                break;
            }
        }
        if let (Err(first), Some(engine)) = (result, &self.settings.engine)
            && first.depends_on_the_client()
        {
            result = match self.try_sound(video, None, Some(engine), parts).await {
                Err(second) if !second.is_precise() => Err(first),
                answer => answer,
            };
        }
        // Given up by the caller, it says nothing of `yt-dlp`.
        if !parts.is_closed() {
            self.change(|state| state.tracker.ended(Asked::Sound, result.err()));
        }
        result
    }

    /// One try, from the description when it is not known.
    async fn try_sound(
        &self,
        video: &VideoId,
        known: Option<Known>,
        engine: Option<&Engine>,
        parts: &mpsc::Sender<SoundPart>,
    ) -> Result<(), Reason> {
        let internal = |_| Reason::Internal;
        let limits = self.settings.limits;
        let known = match known {
            Some(known) => known,
            None => {
                let read = |output: &_| Known::read(output, video);
                let asked = self.run_once(Job::Describe(video), engine, read);
                // Bounded with the wait for its place.
                timeout(2 * limits.duration, asked)
                    .await
                    .unwrap_or(Err(Reason::Unreachable))?
            }
        };
        let start = SoundPart::Start(known.description.duration_ms);
        parts.send(start).await.map_err(|_| Reason::Internal)?;
        let Some(executable) = self.state().executable.clone() else {
            return Err(Reason::Internal);
        };
        let job = Job::Sound(video);
        let mut launch = self.launch(&executable, job.arguments(None), None);
        launch.info = Some(known.info);
        let bounds = StreamLimits {
            duration: limits.sound,
            silence: limits.duration,
        };
        let place = place(&self.sound_places).await.map_err(internal)?;
        let pass = self.pass().await?;
        let (ended, place) = stream(launch, bounds, place, parts).await;
        let result = match ended {
            Ok(ended) if ended.success => Ok(()),
            Ok(ended) => Err(refusal(&ended.stderr, job)),
            Err(error) => Err(Reason::of_run(&error, job)),
        };
        pass.heard(heard(result.err())).await;
        // Only now: what waits for it must know what was heard.
        drop(place);
        result
    }
}

/// Why YouTube did not give a sound, also said in the log.
fn refusal(stderr: &str, job: Job<'_>) -> Reason {
    let stderr = reason::without_the_request(stderr, job);
    let reason = reason::of_error(&stderr);
    tracing::info!("sound: {reason}");
    if reason == Reason::Unknown {
        tracing::warn!("sound: {}", reason::loggable(&stderr));
    }
    reason
}
