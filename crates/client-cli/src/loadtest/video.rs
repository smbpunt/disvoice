//! Video summary of the load test (`--screen`, `--webcams`): pure logic.
//! First picture after `set_video_views` and after each change of version,
//! lost pictures, what each person receives and picture delivery delay. The
//! slow connections are told apart: losing is normal for them.

use std::time::Duration;

use super::client::ClientResult;
use super::sharing::ScreenPart;
use super::sharing::ScreenResult;
use super::stats::{Delays, ms};
use crate::screen::{SentReport, ViewReport};

/// Video summary of all clients.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct VideoSummary {
    /// Shares.
    pub(super) shares: usize,
    /// Webcams.
    pub(super) webcams: usize,
    /// People who watch, slow connections included.
    pub(super) viewers: usize,
    /// What the senders sent.
    pub(super) sent: SentReport,
    /// Views of the good connections.
    pub(super) views: ViewsSummary,
    /// Good connections that the server found slow at least once.
    pub(super) lowered: usize,
    /// Slow connections, if any.
    pub(super) slow: Option<SlowSummary>,
}

/// Views of a group of people.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct ViewsSummary {
    /// Views asked for.
    pub(super) count: usize,
    /// Views that never showed a picture.
    pub(super) blind: usize,
    /// Views whose pictures stopped before the end.
    pub(super) frozen: usize,
    /// Changes of version that brought no picture.
    pub(super) unanswered: u64,
    /// Times a version did not start with a keyframe.
    pub(super) starts_without_keyframe: u64,
    /// First picture after `set_video_views`, in microseconds.
    pub(super) first: Option<Delays>,
    /// First picture after a change of version, in microseconds.
    pub(super) changes: Option<Delays>,
    /// Pictures received.
    pub(super) frames: u64,
    /// Pictures missing.
    pub(super) lost: u64,
    /// Pictures of another video, or without the mark of the view.
    pub(super) misplaced: u64,
    /// Most keyframes received on a view besides the needed ones.
    pub(super) extra_keyframes: u64,
    /// Picture delivery delay, in microseconds.
    pub(super) delays: Option<Delays>,
    /// Sounds of the shares received.
    pub(super) sounds: u64,
    /// What all these people receive together, in Mbit/s, headers included.
    pub(super) total_mbps: f64,
    /// What the one who receives the most receives, in Mbit/s.
    pub(super) most_mbps: f64,
}

/// Slow connections.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SlowSummary {
    /// How many.
    pub(super) people: usize,
    /// Those the server served with less.
    pub(super) lowered: usize,
    /// Their views.
    pub(super) views: ViewsSummary,
}

/// Video summary; `None` without any `screen` session.
pub(super) fn summarize(clients: &[ClientResult]) -> Option<VideoSummary> {
    let results: Vec<(ScreenPart, &ScreenResult)> = clients
        .iter()
        .filter_map(|client| Some((client.plan.screen, client.screen.as_ref()?)))
        .collect();
    if results.is_empty() {
        return None;
    }
    let count = |is: fn(&ScreenPart) -> bool| results.iter().filter(|(part, _)| is(part)).count();
    let group = |slow: bool| -> Vec<&ScreenResult> {
        let watching = results.iter().filter(|(part, _)| part.watches());
        let group = watching.filter(|(part, _)| part.slow == slow);
        group.map(|(_, result)| *result).collect()
    };
    let lowered = |group: &[&ScreenResult]| group.iter().filter(|result| result.lowered).count();
    let (good, slow) = (group(false), group(true));
    Some(VideoSummary {
        shares: count(|part| part.shares),
        webcams: count(|part| part.films),
        viewers: count(|part| part.watches()),
        sent: total_sent(&results),
        views: ViewsSummary::of(&good),
        lowered: lowered(&good),
        slow: (!slow.is_empty()).then(|| SlowSummary {
            people: slow.len(),
            lowered: lowered(&slow),
            views: ViewsSummary::of(&slow),
        }),
    })
}

/// What all the senders sent.
fn total_sent(results: &[(ScreenPart, &ScreenResult)]) -> SentReport {
    let sent = results.iter().map(|(_, result)| result.report.sent);
    sent.fold(SentReport::default(), |total, sent| SentReport {
        frames: total.frames + sent.frames,
        keyframes: total.keyframes + sent.keyframes,
        keyframe_requests: total.keyframe_requests + sent.keyframe_requests,
        bytes: total.bytes + sent.bytes,
    })
}

impl ViewsSummary {
    fn of(group: &[&ScreenResult]) -> Self {
        let views: Vec<&ViewReport> = group
            .iter()
            .flat_map(|result| &result.report.views)
            .collect();
        let sum = |field: fn(&ViewReport) -> u64| views.iter().map(|view| field(view)).sum();
        let rates: Vec<f64> = group.iter().map(|result| received_mbps(result)).collect();
        Self {
            count: views.len(),
            blind: views.iter().filter(|view| view.first.is_none()).count(),
            frozen: views.iter().filter(|view| view.frozen).count(),
            unanswered: sum(|view| view.unanswered),
            starts_without_keyframe: sum(|view| view.starts_without_keyframe),
            first: spread(views.iter().filter_map(|view| view.first)),
            changes: spread(views.iter().flat_map(|view| view.changes.iter().copied())),
            frames: sum(|view| view.frames),
            lost: sum(|view| view.lost),
            misplaced: sum(|view| view.misplaced),
            extra_keyframes: views
                .iter()
                .map(|view| view.extra_keyframes)
                .max()
                .unwrap_or(0),
            delays: Delays::of(
                views
                    .iter()
                    .flat_map(|view| view.delays_us.iter().copied())
                    .collect(),
            ),
            sounds: group.iter().map(|result| result.report.sounds).sum(),
            total_mbps: rates.iter().sum(),
            most_mbps: rates.iter().copied().fold(0.0, f64::max),
        }
    }
}

fn spread(delays: impl Iterator<Item = Duration>) -> Option<Delays> {
    let micros = delays.map(|delay| u64::try_from(delay.as_micros()).unwrap_or(u64::MAX));
    Delays::of(micros.collect())
}

/// What a person receives, in Mbit/s.
fn received_mbps(result: &ScreenResult) -> f64 {
    let seconds = result.report.receiving.as_secs_f64();
    if seconds == 0.0 {
        return 0.0;
    }
    result.report.received_bytes as f64 * 8.0 / 1e6 / seconds
}

/// Video thresholds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct VideoLimits {
    /// First picture of a view, or of a change of version, at the 95th
    /// percentile (ms).
    pub(super) max_first_frame_ms: f64,
    /// Keyframes besides the needed ones, on each view.
    pub(super) max_extra_keyframes: Option<u64>,
}

/// Crossed video threshold, on the good connections.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum VideoFailure {
    /// Some views received nothing.
    Blind(usize),
    /// Some views stopped on the way.
    Frozen(usize),
    /// Some changes of version brought no picture.
    Unanswered(u64),
    /// Some versions did not start with a keyframe.
    NotKeyframeFirst(u64),
    /// Pictures missing.
    Lost(u64),
    /// Pictures of another video.
    Misplaced(u64),
    /// First picture too late at the 95th percentile (ms).
    FirstFrame(f64),
    /// Change of version too slow at the 95th percentile (ms).
    Change(f64),
    /// Too many keyframes on a view.
    ExtraKeyframes(u64),
}

impl VideoFailure {
    /// Description for the report.
    pub(super) fn describe(&self, limits: VideoLimits) -> String {
        let max_first_frame_ms = limits.max_first_frame_ms;
        match self {
            Self::Blind(count) => format!("{count} vue(s) sans aucune image"),
            Self::Frozen(count) => format!("{count} vue(s) figée(s) avant la fin"),
            Self::Unanswered(count) => format!("{count} changement(s) de version sans image"),
            Self::NotKeyframeFirst(count) => {
                format!("{count} version(s) sans image clé en premier")
            }
            Self::Lost(count) => format!("{count} image(s) perdue(s)"),
            Self::Misplaced(count) => format!("{count} image(s) d'une autre vidéo"),
            Self::FirstFrame(p95) => {
                format!("première image p95 {p95:.0} ms > {max_first_frame_ms} ms")
            }
            Self::Change(p95) => {
                format!("changement de version p95 {p95:.0} ms > {max_first_frame_ms} ms")
            }
            Self::ExtraKeyframes(count) => {
                format!("{count} images clés en plus sur une vue, à cause des autres")
            }
        }
    }
}

/// Crossed video thresholds; empty if the measurement succeeds. A slow
/// connection may lose pictures, never receive those of another video. A good
/// connection found slow is told in the report without failing the test: here,
/// it is most often the machine, shared with the simulated clients, that is
/// short of processor.
pub(super) fn verdict(summary: &VideoSummary, limits: VideoLimits) -> Vec<VideoFailure> {
    let views = &summary.views;
    let slow = summary.slow.as_ref().map_or(0, |slow| slow.views.misplaced);
    let misplaced = views.misplaced + slow;
    let late = |delays: Option<Delays>| {
        let p95 = delays.map(|delays| ms(delays.p95_us));
        p95.filter(|p95| *p95 > limits.max_first_frame_ms)
    };
    let extra = views.extra_keyframes;
    let too_many = limits.max_extra_keyframes.is_some_and(|most| extra > most);
    let without = views.starts_without_keyframe;
    [
        (views.blind > 0).then_some(VideoFailure::Blind(views.blind)),
        (views.frozen > 0).then_some(VideoFailure::Frozen(views.frozen)),
        (views.unanswered > 0).then_some(VideoFailure::Unanswered(views.unanswered)),
        (without > 0).then_some(VideoFailure::NotKeyframeFirst(without)),
        (views.lost > 0).then_some(VideoFailure::Lost(views.lost)),
        (misplaced > 0).then_some(VideoFailure::Misplaced(misplaced)),
        late(views.first).map(VideoFailure::FirstFrame),
        late(views.changes).map(VideoFailure::Change),
        too_many.then_some(VideoFailure::ExtraKeyframes(extra)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Prints the video summary.
pub(super) fn print(summary: &VideoSummary) {
    let sent = &summary.sent;
    println!(
        "Vidéo : {} partages, {} spectateurs, {} webcams ; envoyé {} images ({} images clés, {} \
         demandes d'image clé reçues), {:.1} Mo",
        summary.shares,
        summary.viewers,
        summary.webcams,
        sent.frames,
        sent.keyframes,
        sent.keyframe_requests,
        sent.bytes as f64 / 1e6
    );
    print_views(&summary.views);
    println!(
        "Connexions jugées lentes à tort par le serveur : {}",
        summary.lowered
    );
    if let Some(slow) = &summary.slow {
        println!(
            "Connexions lentes : {}, dont {} baissées par le serveur",
            slow.people, slow.lowered
        );
        print_views(&slow.views);
    }
}

fn print_views(views: &ViewsSummary) {
    print_spread("Première image après set_video_views", views.first);
    if views.changes.is_some() || views.unanswered > 0 {
        print_spread(
            "Première image après un changement de version",
            views.changes,
        );
    }
    println!(
        "Vues : {}, dont {} sans image ; {} version(s) sans image clé en premier ; au plus {} \
         image(s) clé(s) en plus par vue ; {} vue(s) figée(s) avant la fin",
        views.count,
        views.blind,
        views.starts_without_keyframe,
        views.extra_keyframes,
        views.frozen
    );
    let expected = views.frames + views.lost;
    println!(
        "Images reçues : {}, perdues {} ({:.3} %), d'une autre vidéo {} ; son des partages {} trames",
        views.frames,
        views.lost,
        views.lost as f64 * 100.0 / expected.max(1) as f64,
        views.misplaced,
        views.sounds
    );
    println!(
        "Débit reçu, en-têtes compris : {:.1} Mbit/s en tout, {:.1} au plus par personne",
        views.total_mbps, views.most_mbps
    );
    print_spread(
        "Délai des images (émission → réception, même machine)",
        views.delays,
    );
}

fn print_spread(what: &str, delays: Option<Delays>) {
    match delays {
        Some(delays) => println!(
            "{what} : médiane {:.1} ms, p95 {:.1} ms, max {:.1} ms",
            ms(delays.median_us),
            ms(delays.p95_us),
            ms(delays.max_us)
        ),
        None => println!("{what} : aucune image"),
    }
}

#[cfg(test)]
mod tests;
