//! One request to YouTube, sounds not included: asked with leave of the gate,
//! which hears how it ended.

use disvoice_protocol::companion::CompanionFailure;
use tokio::time::timeout;

use super::arguments::Job;
use super::gate::{Heard, Pass, delay};
use super::health::Asked;
use super::reason::{self, Reason};
use super::run::{self, Output};
use super::{YtDlp, place};
use crate::settings::Engine;

/// What the end of a run says of the address of this machine.
pub(super) fn heard(failure: Option<Reason>) -> Heard {
    match failure {
        None => Heard::Answer,
        Some(Reason::AddressRefused(phrase)) => Heard::Refusal(phrase),
        Some(reason) if reason.is_answer() => Heard::Answer,
        Some(_) => Heard::Nothing,
    }
}

impl YtDlp {
    /// Leave to ask YouTube, to be asked for once the run has its place.
    pub(super) async fn pass(&self) -> Result<Pass, Reason> {
        let pass = self.settings.gate.pass().await;
        pass.map_err(|_closed| Reason::NotAsked)
    }

    /// What the server is told of `reason`.
    pub(super) fn failure(&self, reason: Reason) -> CompanionFailure {
        // The wait of a late refusal can be over: ask again at once.
        let left = self.settings.gate.refusal().left();
        reason.failure(left.unwrap_or_else(|| delay(1)))
    }

    /// Asks once without JavaScript, then once with the engine of the admin
    /// if it can change the answer.
    pub(super) async fn ask<T>(
        &self,
        job: Job<'_>,
        read: impl Fn(&Output) -> Result<T, Reason>,
    ) -> Result<T, CompanionFailure> {
        let mut result = self.run_once(job, None, &read).await;
        if let (Err(first), Some(engine), Job::Describe(_)) = (&result, &self.settings.engine, job)
            && first.depends_on_the_client()
        {
            // Bounded with the wait for its place: when many videos want the
            // engine, the first reason is worth more than no answer in time.
            let again = self.run_once(job, Some(engine), &read);
            match timeout(self.settings.limits.duration, again).await {
                Ok(Ok(answer)) => result = Ok(answer),
                Ok(Err(second)) if second.is_precise() => result = Err(second),
                Ok(Err(_)) | Err(_) => {}
            }
        }
        let reason = result.as_ref().err().copied();
        self.change(|state| state.tracker.ended(Asked::Answer, reason));
        result.map_err(|reason| self.failure(reason))
    }

    pub(super) async fn run_once<T>(
        &self,
        job: Job<'_>,
        engine: Option<&Engine>,
        read: impl Fn(&Output) -> Result<T, Reason>,
    ) -> Result<T, Reason> {
        let Some(executable) = self.state().executable.clone() else {
            return Err(Reason::Internal);
        };
        let launch = self.launch(&executable, job.arguments(engine), engine);
        let internal = |_| Reason::Internal;
        // The engine first: waiting for it must not keep a place.
        let mut permits = Vec::with_capacity(2);
        if engine.is_some() {
            permits.push(place(&self.engine_place).await.map_err(internal)?);
        }
        permits.push(place(&self.places).await.map_err(internal)?);
        let pass = self.pass().await?;
        let name = job.name();
        let (output, permits) = run::run(launch, self.settings.limits.duration, permits).await;
        let answer = match output {
            Ok(mut output) => {
                output.stderr = reason::without_the_request(&output.stderr, job);
                read(&output).inspect_err(|reason| match (reason, job) {
                    // The words of a search come back in its errors.
                    (Reason::Unknown, Job::Describe(_) | Job::List(_)) => {
                        tracing::warn!("{name}: {}", reason::loggable(&output.stderr));
                    }
                    _ => tracing::info!("{name}: {reason}"),
                })
            }
            Err(error) => Err(Reason::of_run(&error, job)),
        };
        pass.heard(heard(answer.as_ref().err().copied())).await;
        // Only now: what waits for a place must know what was heard.
        drop(permits);
        answer
    }
}
