//! Outgoing audio lines of a participant: each carries the voice of another
//! member of the channel, or its music. Pure negotiation logic, without `Rtc`,
//! network or clock; it is the "who → who" routing table seen from a listener.
//!
//! A line of an offer is never given back: whoever leaves puts theirs to rest,
//! and it then carries someone else (F591). Otherwise the offer would grow with
//! each arrival, until it no longer fits in `MAX_SDP_CHARS`.

use std::time::{Duration, Instant};

use disvoice_protocol::TrackSource;
use str0m::media::Mid;

/// Lines of a participant at most, on top of the one that carries their own
/// voice: 49 others and one music. An offer has no room for more.
pub(crate) const MAX_LINES: usize = 50;

/// Silence of a line before it carries another voice: a late packet of the
/// previous one would come out under the name of the next.
pub(crate) const LINE_REST: Duration = Duration::from_secs(1);

/// Stage of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Opened for `source` in the offer awaiting an answer; `None`: they left
    /// since.
    Opening {
        source: Option<TrackSource>,
        origin: Origin,
    },
    /// Negotiated: the frames of the source are relayed there.
    Open(TrackSource),
    /// To put to rest at the next offer.
    ToRest,
    /// Put to rest in the offer awaiting an answer.
    Settling,
    /// Free for another source.
    Resting,
}

/// Where a line being opened comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// It exists only in the offer.
    Added,
    /// It was resting.
    Reopened,
}

#[derive(Debug, Clone, Copy)]
struct Line {
    mid: Mid,
    stage: Stage,
    /// Since when it carries nothing, unless it is open.
    silent_since: Instant,
}

/// A source without a line.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    source: TrackSource,
    /// Already returned by `Planned::without_line`.
    told: bool,
}

/// Changes of the lines, to carry in an SDP offer.
pub(crate) trait OfferBuilder {
    /// Adds a sending line; returns its `mid`.
    fn add_line(&mut self) -> Mid;
    /// Sends again on line `mid`, at rest.
    fn reopen_line(&mut self, mid: Mid);
    /// Puts line `mid` to rest.
    fn rest_line(&mut self, mid: Mid);
}

/// What an offer changes for the sources.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Planned {
    /// Sources that get a line, and its `mid`, to announce by `voice_track`.
    pub(crate) opened: Vec<(TrackSource, Mid)>,
    /// Sources that wait for a line to be freed; each is told only once.
    pub(crate) without_line: Vec<TrackSource>,
}

/// Outgoing lines of a participant.
#[derive(Debug, Default)]
pub(crate) struct OutgoingTracks {
    lines: Vec<Line>,
    /// In order of arrival.
    waiting: Vec<Waiting>,
}

impl OutgoingTracks {
    /// Requests a line for the sound of `source`.
    pub(crate) fn open(&mut self, source: TrackSource) {
        let served = self.lines.iter().any(|line| line.serves(source));
        if !served && !self.waiting.iter().any(|one| one.source == source) {
            self.waiting.push(Waiting {
                source,
                told: false,
            });
        }
    }

    /// Frees the line of `source` (they left the channel).
    pub(crate) fn stop(&mut self, source: TrackSource, now: Instant) {
        self.waiting.retain(|one| one.source != source);
        for line in self.lines.iter_mut().filter(|line| line.serves(source)) {
            match line.stage {
                // Nothing was sent on it: its silence goes on.
                Stage::Opening { origin, .. } => {
                    line.stage = Stage::Opening {
                        source: None,
                        origin,
                    };
                }
                Stage::Open(_) => {
                    line.stage = Stage::ToRest;
                    line.silent_since = now;
                }
                Stage::ToRest | Stage::Settling | Stage::Resting => {}
            }
        }
    }

    /// Are there changes left to negotiate? A source for which no line is free
    /// counts: `plan` says so.
    pub(crate) fn has_changes(&self) -> bool {
        let to_rest = |line: &Line| line.stage == Stage::ToRest;
        !self.waiting.is_empty() || self.lines.iter().any(to_rest)
    }

    /// Carries the pending changes in an offer.
    pub(crate) fn plan(&mut self, offer: &mut impl OfferBuilder, now: Instant) -> Planned {
        for line in &mut self.lines {
            if line.stage == Stage::ToRest {
                offer.rest_line(line.mid);
                line.stage = Stage::Settling;
            }
        }
        let mut planned = Planned::default();
        for mut one in std::mem::take(&mut self.waiting) {
            if let Some(mid) = self.take_line(one.source, offer, now) {
                planned.opened.push((one.source, mid));
                continue;
            }
            if !one.told {
                planned.without_line.push(one.source);
                one.told = true;
            }
            self.waiting.push(one);
        }
        planned
    }

    /// Opens a line for `source`: the one at rest for the longest time if it
    /// rested enough, otherwise a new one; once there are `MAX_LINES`, it no
    /// longer matters how long it rested. `None`: none is free.
    fn take_line(
        &mut self,
        source: TrackSource,
        offer: &mut impl OfferBuilder,
        now: Instant,
    ) -> Option<Mid> {
        let full = self.lines.len() >= MAX_LINES;
        let oldest = self
            .lines
            .iter_mut()
            .filter(|line| line.stage == Stage::Resting)
            .min_by_key(|line| line.silent_since);
        if let Some(line) = oldest
            && (full || now.saturating_duration_since(line.silent_since) >= LINE_REST)
        {
            offer.reopen_line(line.mid);
            line.stage = Stage::Opening {
                source: Some(source),
                origin: Origin::Reopened,
            };
            return Some(line.mid);
        }
        if full {
            return None;
        }
        let mid = offer.add_line();
        self.lines.push(Line {
            mid,
            stage: Stage::Opening {
                source: Some(source),
                origin: Origin::Added,
            },
            silent_since: now,
        });
        Some(mid)
    }

    /// The client accepted the offer.
    pub(crate) fn confirm(&mut self) {
        for line in &mut self.lines {
            line.stage = match line.stage {
                Stage::Opening {
                    source: Some(source),
                    ..
                } => Stage::Open(source),
                Stage::Opening { source: None, .. } => Stage::ToRest,
                Stage::Settling => Stage::Resting,
                stage @ (Stage::Open(_) | Stage::ToRest | Stage::Resting) => stage,
            };
        }
    }

    /// The offer was abandoned: its changes will be renegotiated. The lines
    /// that existed before go back to what they were in `session` too: it
    /// changes them before the answer, and the next offer would otherwise find
    /// nothing to change.
    pub(crate) fn rollback(&mut self, session: &mut impl OfferBuilder) {
        let mut again = Vec::new();
        self.lines.retain_mut(|line| match line.stage {
            Stage::Opening { source, origin } => {
                again.extend(source.map(|source| Waiting {
                    source,
                    told: false,
                }));
                match origin {
                    Origin::Added => false,
                    Origin::Reopened => {
                        session.rest_line(line.mid);
                        line.stage = Stage::Resting;
                        true
                    }
                }
            }
            Stage::Settling => {
                session.reopen_line(line.mid);
                line.stage = Stage::ToRest;
                true
            }
            Stage::Open(_) | Stage::ToRest | Stage::Resting => true,
        });
        // They came before those who wait.
        again.append(&mut self.waiting);
        self.waiting = again;
    }

    /// Negotiated line that carries the sound of `source`.
    pub(crate) fn route(&self, source: TrackSource) -> Option<Mid> {
        self.lines
            .iter()
            .find(|line| line.stage == Stage::Open(source))
            .map(|line| line.mid)
    }
}

impl Line {
    /// Does it carry `source`, or will it once the offer is accepted?
    fn serves(&self, source: TrackSource) -> bool {
        match self.stage {
            Stage::Opening {
                source: Some(carried),
                ..
            }
            | Stage::Open(carried) => carried == source,
            Stage::Opening { source: None, .. }
            | Stage::ToRest
            | Stage::Settling
            | Stage::Resting => false,
        }
    }
}

#[cfg(test)]
mod tests;
