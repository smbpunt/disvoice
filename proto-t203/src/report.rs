//! `journal.txt` and `resultat.txt`, in French.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::kit::{Event, Kind};
use crate::reason::Reason;

fn date(at: u64) -> String {
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = (at / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let (hour, minute) = (at % 86_400 / 3600, at % 3600 / 60);
    format!("{day:02}/{month:02} {hour:02}:{minute:02} UTC")
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Search => "recherche",
        Kind::Describe => "informations",
        Kind::Sound => "début du son",
        Kind::SoundWithDeno => "début du son avec Deno",
        Kind::SoundWithQuickJs => "début du son avec QuickJS",
    }
}

fn reason_name(reason: Reason) -> &'static str {
    match reason {
        Reason::NotFound => "vidéo introuvable ou privée",
        Reason::NotPlayable => "vidéo non lisible (pays, format)",
        Reason::Live => "direct",
        Reason::AdultsOnly => "réservée aux adultes",
        Reason::TooLong => "trop longue",
        Reason::Blocked => "YouTube refuse l'adresse (« not a bot »)",
        Reason::RateLimited => "YouTube : trop de demandes",
        Reason::LinkRefused => "YouTube refuse le lien du son (403)",
        Reason::Network => "réseau",
        Reason::Timeout => "pas de réponse en 120 secondes",
        Reason::Unknown => "autre",
    }
}

fn seconds(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0).replace('.', ",")
}

pub fn journal_line(event: &Event, number: usize, total: usize) -> String {
    match event {
        Event::Start { at } => format!("{} — démarrage (demande {number} sur {total})", date(*at)),
        Event::Version { at, version } => format!(
            "{} — yt-dlp {version} installé, signature et somme vérifiées",
            date(*at)
        ),
        Event::UpdateFailed { at, error } => {
            format!("{} — yt-dlp : mise à jour impossible ({error})", date(*at))
        }
        Event::Request {
            at,
            kind,
            ok,
            ms,
            reason,
            tries,
            skipped,
            memory_mb,
            subject,
            error,
        } => {
            let result = match (ok, skipped, reason) {
                (true, _, _) => format!(
                    "réussie en {}, {memory_mb} Mo{}",
                    seconds(*ms),
                    match tries {
                        2 => ", au deuxième essai",
                        3 => ", au troisième essai",
                        4 => ", au quatrième essai, avec Deno",
                        _ => "",
                    }
                ),
                (_, true, _) => "non envoyée, pause après un refus de YouTube".into(),
                (_, _, reason) => format!(
                    "ÉCHEC, {} ({})",
                    reason_name(reason.unwrap_or(Reason::Unknown)),
                    error.as_deref().unwrap_or("sans message")
                ),
            };
            format!(
                "{} — {number}/{total} {} « {subject} » : {result}",
                date(*at),
                kind_name(*kind)
            )
        }
    }
}

fn rate(ok: usize, all: usize) -> String {
    format!(
        "{:.1} % ({ok} sur {all})",
        100.0 * ok as f64 / all.max(1) as f64
    )
    .replace('.', ",")
}

/// `part` of the sorted values, by the nearest rank.
pub fn percentile(sorted: &[u64], part: f64) -> u64 {
    let rank = (part * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.max(1) - 1).copied().unwrap_or(0)
}

struct Request {
    at: u64,
    kind: Kind,
    ok: bool,
    ms: u64,
    reason: Option<Reason>,
    tries: u8,
    skipped: bool,
    memory: u64,
}

pub fn text(events: &[Event], total: usize) -> String {
    let requests: Vec<Request> = events
        .iter()
        .filter_map(|e| match e {
            Event::Request {
                at,
                kind,
                ok,
                ms,
                reason,
                tries,
                skipped,
                memory_mb,
                ..
            } => Some(Request {
                at: *at,
                kind: *kind,
                ok: *ok,
                ms: *ms,
                reason: *reason,
                tries: *tries,
                skipped: *skipped,
                memory: *memory_mb,
            }),
            _ => None,
        })
        .collect();
    let mut out = String::new();
    let state = if requests.len() >= total {
        "TERMINÉ"
    } else {
        "EN COURS"
    };
    let _ = writeln!(
        out,
        "Disvoice, essai T203.1 : yt-dlp depuis ce NAS\nÉtat : {state}, {} demandes sur {total}",
        requests.len()
    );
    if let (Some(first), Some(last)) = (requests.first(), requests.last()) {
        let _ = writeln!(
            out,
            "Du {} au {}, architecture {}",
            date(first.at),
            date(last.at),
            std::env::consts::ARCH
        );
    }
    let (trials, requests): (Vec<_>, Vec<_>) = requests.into_iter().partition(|r| is_trial(r.kind));
    let good = requests.iter().filter(|r| r.ok).count();
    let _ = writeln!(
        out,
        "\nRéussites : {}, attendu 95 %",
        rate(good, requests.len())
    );
    let network = |r: &&Request| r.reason != Some(Reason::Network);
    let online = requests.iter().filter(network).count();
    let _ = writeln!(
        out,
        "Sans compter les coupures de réseau : {}",
        rate(good, online)
    );
    let wanted = [
        (Kind::Search, " (attendu 4 s)"),
        (Kind::Describe, ""),
        (Kind::Sound, " (attendu 8 s)"),
    ];
    kinds(&mut out, &requests, &wanted);
    for (number, name) in [
        (2, "deuxième essai"),
        (3, "troisième essai"),
        (4, "quatrième essai, avec Deno"),
    ] {
        let count = requests.iter().filter(|r| r.tries == number).count();
        let _ = writeln!(out, "Réussies seulement au {name} : {count}");
    }
    failures(&mut out, &requests);
    let _ = writeln!(
        out,
        "\nÀ part, un seul essai, pour choisir le moteur JavaScript :"
    );
    let engines = [(Kind::SoundWithDeno, ""), (Kind::SoundWithQuickJs, "")];
    kinds(&mut out, &trials, &engines);
    let _ = writeln!(out, "\nRéussites par tranche de 6 heures :");
    for (n, part) in requests.chunks(60).enumerate() {
        let _ = writeln!(
            out,
            "  {} : {}",
            n + 1,
            rate(part.iter().filter(|r| r.ok).count(), part.len())
        );
    }
    let mut memory: Vec<u64> = requests
        .iter()
        .chain(&trials)
        .filter(|r| !r.skipped)
        .map(|r| r.memory)
        .collect();
    memory.sort_unstable();
    let _ = writeln!(
        out,
        "\nMémoire pendant une demande : médiane {} Mo, maximum {} Mo",
        percentile(&memory, 0.5),
        percentile(&memory, 1.0)
    );
    let starts = events
        .iter()
        .filter(|e| matches!(e, Event::Start { .. }))
        .count();
    let _ = writeln!(out, "Démarrages du programme : {starts}");
    for event in events {
        match event {
            Event::Version { at, version } => {
                let _ = writeln!(out, "yt-dlp {version} installé le {}", date(*at));
            }
            Event::UpdateFailed { at, error } => {
                let _ = writeln!(out, "Mise à jour impossible le {} : {error}", date(*at));
            }
            Event::Start { .. } | Event::Request { .. } => {}
        }
    }
    out
}

fn kinds(out: &mut String, requests: &[Request], kinds: &[(Kind, &str)]) {
    for (kind, target) in kinds {
        let all: Vec<_> = requests.iter().filter(|r| r.kind == *kind).collect();
        let mut times: Vec<u64> = all.iter().filter(|r| r.ok).map(|r| r.ms).collect();
        times.sort_unstable();
        let _ = writeln!(
            out,
            "  {} : {}, médiane {}, p95 {}{target}",
            kind_name(*kind),
            rate(times.len(), all.len()),
            seconds(percentile(&times, 0.5)),
            seconds(percentile(&times, 0.95)),
        );
    }
}

/// Requests made only to time an engine: apart from the rate of successes.
fn is_trial(kind: Kind) -> bool {
    matches!(kind, Kind::SoundWithDeno | Kind::SoundWithQuickJs)
}

fn failures(out: &mut String, requests: &[Request]) {
    let mut reasons: BTreeMap<Reason, (usize, usize)> = BTreeMap::new();
    for request in requests.iter().filter(|r| !r.ok) {
        let count = reasons
            .entry(request.reason.unwrap_or(Reason::Unknown))
            .or_default();
        count.0 += 1;
        count.1 += usize::from(request.skipped);
    }
    let _ = writeln!(
        out,
        "\nÉchecs :{}",
        if reasons.is_empty() { " aucun" } else { "" }
    );
    for (reason, (count, skipped)) in reasons {
        let _ = write!(out, "  {} : {count}", reason_name(reason));
        let _ = writeln!(
            out,
            "{}",
            if skipped > 0 {
                format!(", dont {skipped} non envoyées pendant une pause")
            } else {
                String::new()
            }
        );
    }
}
