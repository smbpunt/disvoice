//! Figures of the music, and their limits (T218).

use std::time::Duration;

use super::BustleResult;
use super::conductor::Changes;
use super::heard::Worth;
use crate::loadtest::args::MusicArgs;
use crate::loadtest::client::ClientResult;
use crate::loadtest::stats::{ms, percentile};

/// Queue that F548 asks for, the piece that plays included.
const LONG_QUEUE: usize = 200;

/// Longest time between the launches and the measurement.
const SETUP_SECONDS: u64 = 60;

/// Frames of a second.
const FRAMES: u64 = 50;

/// Figures of all the clients.
#[derive(Debug)]
pub(in crate::loadtest) struct Summary {
    listeners: usize,
    /// Fewest frames received by a client.
    fewest: u64,
    worth: Worth,
    changes: Changes,
    first_sounds: Vec<Duration>,
}

/// Gathers what everyone heard.
pub(in crate::loadtest) fn summarize(clients: &[ClientResult], bustle: BustleResult) -> Summary {
    let mut worth = Worth::default();
    let mut fewest = u64::MAX;
    for client in clients {
        let theirs = client.music.worth();
        fewest = fewest.min(theirs.received);
        worth.add(theirs);
    }
    worth.deviations_us.sort_unstable();
    let mut first_sounds = bustle.first_sounds;
    first_sounds.sort_unstable();
    Summary {
        listeners: clients.len(),
        fewest,
        worth,
        changes: bustle.changes,
        first_sounds,
    }
}

/// Prints the figures; the limits that are crossed.
pub(in crate::loadtest) fn print(summary: &Summary, args: &MusicArgs, seconds: u64) -> Vec<String> {
    let (worth, changes) = (&summary.worth, &summary.changes);
    let cadence = Cadence::of(&worth.deviations_us);
    let slowest = summary.first_sounds.last().copied().unwrap_or_default();
    println!(
        "Musique : {} auditeurs, {} trames reçues ({} au moins chacun), {} perdues, \
         {} en désordre, {} étrangères, {} temps vides en plein morceau",
        summary.listeners,
        worth.received,
        summary.fewest,
        worth.lost,
        worth.disordered,
        worth.foreign,
        worth.empty
    );
    println!(
        "Écart de cadence de la musique : p99 {:.2} ms, max {:.2} ms",
        ms(cadence.p99_us),
        ms(cadence.max_us)
    );
    println!(
        "Sauts et morceaux suivants entendus : {}, silence le plus long {} ms",
        worth.cuts,
        worth.silence.as_millis()
    );
    println!(
        "File de {} éléments au moins : {} déplacements ; {} sauts ; {} refus",
        changes.shortest.unwrap_or(0),
        changes.moved,
        changes.jumped,
        changes.refused
    );
    println!(
        "Arrivées en cours de morceau : {}, premier son au plus tard après {} ms",
        summary.first_sounds.len(),
        slowest.as_millis()
    );
    let played = (seconds + SETUP_SECONDS) / u64::from(args.piece_seconds) + 1;
    let limits = Limits {
        args,
        least: seconds.saturating_sub(1) * FRAMES,
        queue: LONG_QUEUE.saturating_sub(usize::try_from(played).unwrap_or(LONG_QUEUE)),
    };
    limits.crossed(summary, cadence, slowest)
}

/// Distance of the frames to their beat.
#[derive(Debug, Clone, Copy, Default)]
struct Cadence {
    p99_us: u64,
    max_us: u64,
}

impl Cadence {
    /// Of these distances, sorted.
    fn of(sorted: &[u64]) -> Self {
        match sorted.last() {
            Some(max_us) => Self {
                p99_us: percentile(sorted, 99),
                max_us: *max_us,
            },
            None => Self::default(),
        }
    }
}

struct Limits<'a> {
    args: &'a MusicArgs,
    /// Frames that each must have received.
    least: u64,
    /// Entries that the long queue must have kept: those that played left it.
    queue: usize,
}

impl Limits<'_> {
    fn crossed(&self, summary: &Summary, cadence: Cadence, slowest: Duration) -> Vec<String> {
        let mut checks = self.frames(summary);
        checks.extend(self.times(summary.worth.silence, cadence, slowest));
        checks.extend(self.changes(&summary.changes));
        let crossed = checks.into_iter().filter(|(crossed, _)| *crossed);
        crossed.map(|(_, what)| what).collect()
    }

    /// Did everyone receive every frame?
    fn frames(&self, summary: &Summary) -> Vec<(bool, String)> {
        let (fewest, least, worth) = (summary.fewest, self.least, &summary.worth);
        let wrong = worth.lost + worth.disordered + worth.foreign + worth.empty;
        vec![
            (
                fewest < least,
                format!("{fewest} trames de musique, {least} attendues"),
            ),
            (
                wrong > 0,
                format!("{wrong} trame(s) de musique perdues, en désordre, étrangères ou vides"),
            ),
        ]
    }

    /// Did they come in time?
    fn times(&self, silence: Duration, cadence: Cadence, first: Duration) -> [(bool, String); 4] {
        let (p99, max) = (ms(cadence.p99_us), ms(cadence.max_us));
        let (silence, first) = (silence.as_millis(), first.as_millis());
        let MusicArgs {
            max_cadence_p99_ms,
            max_cadence_ms,
            max_silence_ms,
            max_first_sound_ms,
            ..
        } = self.args;
        [
            (
                p99 > *max_cadence_p99_ms,
                format!("cadence p99 {p99:.2} ms > {max_cadence_p99_ms} ms"),
            ),
            (
                max > *max_cadence_ms,
                format!("cadence max {max:.2} ms > {max_cadence_ms} ms"),
            ),
            (
                silence > u128::from(*max_silence_ms),
                format!("silence de {silence} ms > {max_silence_ms} ms"),
            ),
            (
                first > u128::from(*max_first_sound_ms),
                format!("premier son après {first} ms > {max_first_sound_ms} ms"),
            ),
        ]
    }

    /// Did the queue stay long, and take every change?
    fn changes(&self, changes: &Changes) -> [(bool, String); 2] {
        // It never changed: as good as empty.
        let (shortest, refused) = (changes.shortest.unwrap_or(0), changes.refused);
        [
            (
                shortest < self.queue,
                format!("file de {shortest} éléments seulement"),
            ),
            (
                refused > 0,
                format!("{refused} demande(s) refusée(s) à l'admin"),
            ),
        ]
    }
}
