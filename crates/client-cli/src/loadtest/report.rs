//! Load test report: one line per listener, the totals, the relay delay, the
//! memory and processor time of the server, the video and music summaries and
//! the verdict.

use anyhow::bail;

use super::client::Part;
use super::memory::MemorySource;
use super::stats::{self, Counts, Delays, Failure, Limits, MemoryReading, mib, ms};
use super::{LoadtestArgs, Measured, music, video};

/// Prints the report; error (non-zero exit code) if a threshold is crossed.
pub(super) fn print(
    args: &LoadtestArgs,
    measured: &Measured,
    memory: Option<&MemorySource>,
) -> anyhow::Result<()> {
    let (totals, delays) = print_listeners(measured);
    print_totals(measured, totals, delays, memory);
    let limits = Limits {
        max_loss_percent: args.max_loss_percent,
        max_p95_delay_ms: args.max_p95_delay_ms,
        max_rss_mib: args.max_rss_mib,
    };
    let mut failures: Vec<String> = stats::verdict(totals, delays, measured.memory, limits)
        .iter()
        .map(|failure| describe(failure, limits))
        .collect();
    if let Some(summary) = video::summarize(&measured.clients) {
        video::print(&summary);
        let limits = video::VideoLimits {
            max_first_frame_ms: args.video.max_first_frame_ms,
            max_extra_keyframes: args.video.max_extra_keyframes(args.seconds),
        };
        let crossed = video::verdict(&summary, limits);
        failures.extend(crossed.iter().map(|failure| failure.describe(limits)));
    }
    if let Some(summary) = &measured.music {
        failures.extend(music::print(summary, &args.music, args.seconds));
    }
    if failures.is_empty() {
        println!("Verdict : RÉUSSI");
        return Ok(());
    }
    for failure in &failures {
        println!("  échec : {failure}");
    }
    bail!(
        "test de charge ÉCHOUÉ ({} seuil(s) franchi(s))",
        failures.len()
    )
}

/// One line per listener; returns the totals and the delays of all.
fn print_listeners(measured: &Measured) -> (Counts, Option<Delays>) {
    println!();
    println!(
        "Par auditeur ({} trames mesurées par locuteur) :",
        measured.frames_per_speaker
    );
    println!(
        "  client  utilisateur  canal  rôle      attendues  reçues  perdues  mal attribuées  vidéo"
    );
    let mut totals = Counts::default();
    let mut delays = Vec::new();
    for client in &measured.clients {
        let counts = client.counts;
        totals += counts;
        delays.extend_from_slice(&client.delays_us);
        println!(
            "  {:>6}  {:>11}  {:>5}  {:<8}  {:>9}  {:>6}  {:>7}  {:>14}  {}",
            client.plan.index,
            client.user.get(),
            client.plan.channel.get(),
            client.plan.part.label(),
            counts.expected,
            counts.received,
            counts.lost,
            counts.misattributed,
            client.plan.screen.label()
        );
    }
    (totals, Delays::of(delays))
}

fn print_totals(
    measured: &Measured,
    totals: Counts,
    delays: Option<Delays>,
    memory: Option<&MemorySource>,
) {
    let speakers = measured
        .clients
        .iter()
        .filter(|client| client.plan.part == Part::Speaker)
        .count();
    println!();
    println!(
        "Clients : {} dont {speakers} locuteurs ; tous en vocal et s'entendant après {:.1} s",
        measured.clients.len(),
        measured.setup.as_secs_f64()
    );
    println!(
        "Trames : {} attendues, {} reçues, {} perdues ({:.3} %), {} mal attribuées, {} en double",
        totals.expected,
        totals.received,
        totals.lost,
        stats::loss_percent(totals),
        totals.misattributed,
        totals.duplicates
    );
    match delays {
        Some(delays) => println!(
            "Délai de relais (émission → réception, même machine) : médiane {:.2} ms, \
             p95 {:.2} ms, max {:.2} ms",
            ms(delays.median_us),
            ms(delays.p95_us),
            ms(delays.max_us)
        ),
        None => println!("Délai de relais : aucune trame reçue"),
    }
    match measured.cpu_percent {
        Some(percent) => println!("Processeur du serveur : {percent:.0} % d'un cœur en moyenne"),
        None => println!("Processeur du serveur : non mesuré (--server-bin ou --server-pid)"),
    }
    match (memory, measured.memory) {
        (Some(source), MemoryReading::Peak(kib)) => {
            println!("Mémoire du serveur ({source:?}) : pic {:.1} Mio", mib(kib));
        }
        (Some(source), MemoryReading::Unreadable | MemoryReading::NotRequested) => {
            println!("Mémoire du serveur ({source:?}) : lecture impossible");
        }
        (None, _) => println!(
            "Mémoire du serveur : non mesurée (--server-bin, --server-pid ou --docker-container)"
        ),
    }
}

fn describe(failure: &Failure, limits: Limits) -> String {
    match failure {
        Failure::NoFrames => "aucune trame mesurée reçue".to_owned(),
        Failure::Loss(percent) => format!("pertes {percent:.3} % > {} %", limits.max_loss_percent),
        Failure::Misattributed(count) => format!("{count} trame(s) mal attribuée(s)"),
        Failure::Delay(p95) => format!("délai p95 {p95:.2} ms > {} ms", limits.max_p95_delay_ms),
        Failure::Memory(mib) => format!(
            "mémoire du serveur {mib:.1} Mio > {} Mio",
            limits.max_rss_mib
        ),
        Failure::MemoryUnreadable => "mémoire du serveur demandée mais illisible".to_owned(),
    }
}
