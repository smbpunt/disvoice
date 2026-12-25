//! The 48-hour trial on Bastien's NAS: one request every five minutes, a
//! readable journal, a result, and nothing lost by a restart. The texts are
//! in French: they are for him.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::ids::{SearchText, VideoId};
use crate::reason::{Reason, classify, error_line};
use crate::ytdlp::{Client, Engine, Job, Tools};
use crate::{opus_toc, report, sound, update};

const VIDEOS: &str = include_str!("../lists/kit-videos.txt");
const SEARCHES: &str = include_str!("../lists/kit-recherches.txt");
const LIMIT: Duration = Duration::from_secs(120);
const DAY: u64 = 24 * 3600;
/// After a refusal of the address, no request for half an hour.
const BLOCKED_PAUSE: u64 = 1800;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Search,
    Describe,
    Sound,
    /// Sound with the player code of YouTube run on this NAS, by each engine.
    SoundWithDeno,
    SoundWithQuickJs,
}

/// One round: twelve requests, two of them with an engine.
const ROUND: [Kind; 12] = [
    Kind::Search,
    Kind::Describe,
    Kind::Sound,
    Kind::Search,
    Kind::Describe,
    Kind::SoundWithDeno,
    Kind::Search,
    Kind::Describe,
    Kind::Sound,
    Kind::Search,
    Kind::Describe,
    Kind::SoundWithQuickJs,
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Start {
        at: u64,
    },
    Version {
        at: u64,
        version: String,
    },
    UpdateFailed {
        at: u64,
        error: String,
    },
    Request {
        at: u64,
        kind: Kind,
        ok: bool,
        ms: u64,
        reason: Option<Reason>,
        /// The try that succeeded: up to 3 without script, 4 with Deno.
        tries: u8,
        /// Not sent, the address having just been refused.
        skipped: bool,
        memory_mb: u64,
        subject: String,
        error: Option<String>,
    },
}

/// Time taken, or why it failed with the words of `yt-dlp`.
type Outcome = Result<Duration, (Reason, Option<String>)>;

struct Kit {
    dir: PathBuf,
    tools: Tools,
    interval: u64,
    total: usize,
    events: Vec<Event>,
    blocked_until: u64,
    checked: u64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn number(name: &str, default: u64) -> u64 {
    env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn lines(text: &'static str) -> Vec<&'static str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

pub fn run() -> Result<()> {
    // Process 1 of a container ignores the signals it does not handle.
    let mut signals = signal_hook::iterator::Signals::new([15, 2])?;
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            std::process::exit(0);
        }
    });
    let dir = PathBuf::from(env::var("DATA").unwrap_or("/data".into()));
    fs::create_dir_all(dir.join("yt-dlp"))?;
    let text = fs::read_to_string(dir.join("etat.jsonl")).unwrap_or_default();
    let mut kit = Kit {
        // A line cut by a power failure is not readable: it is skipped.
        events: text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect(),
        interval: number("INTERVALLE_SECONDES", 300).max(5),
        total: number("NOMBRE_DEMANDES", 576) as usize,
        tools: Tools {
            ytdlp: PathBuf::new(),
            engines: "/usr/bin".into(),
            cache: Some(dir.join("cache")),
            tmp: env::temp_dir(),
            client: Client::Plain,
        },
        dir,
        blocked_until: 0,
        checked: 0,
    };
    if kit.done() < kit.total {
        kit.keep(Event::Start { at: now() })?;
    }
    while kit.done() < kit.total {
        kit.turn()?;
    }
    kit.write_result()?;
    println!("{}", report::text(&kit.events, kit.total));
    println!(
        "ESSAI TERMINÉ : plus aucune demande n'est faite. Voir LISEZMOI.txt pour récupérer le résultat et tout enlever."
    );
    // Ending here would make Docker start it again for ever.
    loop {
        thread::park();
    }
}

impl Kit {
    fn done(&self) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e, Event::Request { .. }))
            .count()
    }

    fn keep(&mut self, event: Event) -> Result<()> {
        let line = report::journal_line(&event, self.done() + 1, self.total);
        println!("{line}");
        append(&self.dir.join("journal.txt"), &line)?;
        append(
            &self.dir.join("etat.jsonl"),
            &serde_json::to_string(&event)?,
        )?;
        self.events.push(event);
        self.write_result()
    }

    fn write_result(&self) -> Result<()> {
        let new = self.dir.join("resultat.new");
        fs::write(&new, report::text(&self.events, self.total))?;
        Ok(fs::rename(new, self.dir.join("resultat.txt"))?)
    }

    fn turn(&mut self) -> Result<()> {
        let last = self.events.iter().rev().find_map(|e| match e {
            Event::Request { at, .. } => Some(*at),
            _ => None,
        });
        // The clock of a NAS can jump: never more than one interval.
        let wait = last.map_or(0, |at| {
            (at + self.interval)
                .saturating_sub(now())
                .min(self.interval)
        });
        thread::sleep(Duration::from_secs(wait));
        if !self.prepare()? {
            thread::sleep(Duration::from_secs(self.interval));
            return Ok(());
        }
        let done = self.done();
        let kind = ROUND[done % ROUND.len()];
        let list = lines(if kind == Kind::Search {
            SEARCHES
        } else {
            VIDEOS
        });
        // Information and sound of a round are on different videos.
        let place = done / 3
            + if kind == Kind::Describe {
                list.len() / 2
            } else {
                0
            };
        let subject = list[place % list.len()];
        let at = now();
        if at < self.blocked_until {
            return self.keep(Event::Request {
                at,
                kind,
                ok: false,
                ms: 0,
                reason: Some(Reason::Blocked),
                tries: 0,
                skipped: true,
                memory_mb: 0,
                subject: subject.into(),
                error: None,
            });
        }
        let sampler = Sampler::start();
        let (outcome, tries) = self.with_tries(kind, subject);
        let memory_mb = sampler.stop();
        let (ok, ms, reason, error) = match outcome {
            Ok(took) => (true, took.as_millis() as u64, None, None),
            Err((reason, error)) => (false, 0, Some(reason), error.map(|e| clean(&e))),
        };
        if reason.is_some_and(Reason::stops_everything) {
            self.blocked_until = now() + BLOCKED_PAUSE;
        }
        self.keep(Event::Request {
            at,
            kind,
            ok,
            ms,
            reason,
            tries,
            skipped: false,
            memory_mb,
            subject: subject.into(),
            error,
        })
    }

    /// The newest `yt-dlp`, looked for at the start and every day.
    fn prepare(&mut self) -> Result<bool> {
        let dir = self.dir.join("yt-dlp");
        if self.checked == 0 || now().saturating_sub(self.checked) > DAY {
            self.checked = now().max(1);
            let old = update::current(&dir);
            let tools = self.tools.clone();
            // The first version has nothing to be compared with.
            let witness = |new: &Path| -> Result<()> {
                if old.is_none() {
                    return Ok(());
                }
                let id = VideoId::parse(lines(VIDEOS)[0])?;
                let tools = Tools {
                    ytdlp: new.into(),
                    cache: None,
                    ..tools
                };
                let answer = tools.text(&Job::Describe(&id), LIMIT)?;
                ensure!(
                    answer.ok,
                    "{}",
                    error_line(&answer.stderr).unwrap_or("no answer")
                );
                Ok(())
            };
            let at = now();
            match update::update(&update::GitHub::new(), &dir, witness) {
                Ok(update::Update::AlreadyLatest(_)) => {}
                Ok(update::Update::Installed { to, .. }) => {
                    self.keep(Event::Version { at, version: to })?
                }
                Err(error) => self.keep(Event::UpdateFailed {
                    at,
                    error: clean(&format!("{error:#}")),
                })?,
            }
        }
        let Some(version) = update::current(&dir) else {
            self.checked = 0;
            return Ok(false);
        };
        self.tools.ytdlp = update::executable(&dir.join(version));
        Ok(true)
    }

    /// Without script, up to three times while the link of the sound is
    /// refused (one time in four on 2026-12-25, at random), then with script.
    fn with_tries(&self, kind: Kind, subject: &str) -> (Outcome, u8) {
        let started = Instant::now();
        let first = self.request(kind, subject, &self.tools);
        let mut last = first.as_ref().err().map(|(reason, _)| *reason);
        let clients = [
            (2, Client::Plain),
            (3, Client::Plain),
            (4, Client::Script(Engine::Deno)),
        ];
        for (number, client) in clients {
            let useful = match last {
                Some(Reason::LinkRefused) => true,
                Some(Reason::NotPlayable | Reason::Unknown) => client != Client::Plain,
                _ => false,
            };
            if !useful || !matches!(kind, Kind::Describe | Kind::Sound) {
                continue;
            }
            thread::sleep(Duration::from_secs(1));
            let before = started.elapsed();
            let tools = Tools {
                client,
                ..self.tools.clone()
            };
            match self.request(kind, subject, &tools) {
                Ok(took) => return (Ok(before + took), number),
                Err((reason, _)) => last = Some(reason),
            }
        }
        (first, 1)
    }

    fn request(&self, kind: Kind, subject: &str, tools: &Tools) -> Outcome {
        let broken = |e: anyhow::Error| (Reason::Unknown, Some(format!("{e:#}")));
        if kind == Kind::Sound {
            return self.sound(subject, tools);
        }
        let engine = match kind {
            Kind::SoundWithDeno => Some(Engine::Deno),
            Kind::SoundWithQuickJs => Some(Engine::QuickJs),
            Kind::Search | Kind::Describe | Kind::Sound => None,
        };
        if let Some(engine) = engine {
            let tools = Tools {
                client: Client::Script(engine),
                ..tools.clone()
            };
            return self.sound(subject, &tools);
        }
        let answer = match kind {
            Kind::Search => {
                let text = SearchText::parse(subject).map_err(broken)?;
                tools.text(&Job::Search(&text, 5), LIMIT)
            }
            _ => {
                let id = VideoId::parse(subject).map_err(broken)?;
                tools.text(&Job::Describe(&id), LIMIT)
            }
        }
        .map_err(broken)?;
        let json: serde_json::Value = serde_json::from_slice(&answer.stdout).unwrap_or_default();
        let complete = match kind {
            Kind::Search => json["entries"].as_array().is_some_and(|e| !e.is_empty()),
            _ => json["duration"].is_number(),
        };
        if answer.ok && complete {
            return Ok(answer.took);
        }
        let error = error_line(&answer.stderr).map(str::to_owned);
        Err((classify(&answer.stderr, answer.timed_out), error))
    }

    /// Time to the first packet; a success needs ten good seconds.
    fn sound(&self, subject: &str, tools: &Tools) -> Outcome {
        let broken = |e: anyhow::Error| (Reason::Unknown, Some(format!("{e:#}")));
        let id = VideoId::parse(subject).map_err(broken)?;
        let running = tools.start(&Job::Sound(&id)).map_err(broken)?;
        let started = running.started;
        let path = tools.tmp.join("son.webm");
        let mut opened = sound::open(running, &path, 2 << 20).map_err(broken)?;
        let mut first = None;
        let mut good = 0;
        while good < 500 && started.elapsed() < LIMIT {
            let Some(frame) = opened.first() else { break };
            first.get_or_insert_with(|| started.elapsed());
            let right = opus_toc::read(&frame.data).is_some_and(|t| t.micros == 20_000);
            if !right || frame.data.len() > 1000 {
                break;
            }
            good += 1;
        }
        let status = if first.is_none() {
            opened.running.wait(LIMIT)
        } else {
            Some(true)
        };
        let demuxer = opened.demuxer.as_ref().err().map(|e| format!("{e:#}"));
        let stderr = opened.stop();
        let _ = fs::remove_file(path);
        match first {
            Some(first) if good == 500 => Ok(first),
            Some(_) => Err((
                Reason::Unknown,
                Some(format!("{good} trames bonnes sur 500")),
            )),
            None => {
                let error = error_line(&stderr).map(str::to_owned).or(demuxer);
                Err((classify(&stderr, status.is_none()), error))
            }
        }
    }
}

fn append(path: &Path, line: &str) -> Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")?;
    Ok(file.sync_data()?)
}

/// No address in the journal: neither a link nor an IP.
pub fn clean(text: &str) -> String {
    let private = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let v4 = word.split('.').count() == 4 && word.split('.').all(|p| p.parse::<u8>().is_ok());
        let v6 = word.matches(':').count() >= 2
            && word
                .chars()
                .all(|c| c.is_ascii_hexdigit() || ":.%[]".contains(c));
        v4 || v6
    };
    let words = text.split_whitespace().map(|w| {
        if w.contains("://") || w.contains("googlevideo") {
            "[lien]"
        } else if private(w) {
            "[adresse]"
        } else {
            w
        }
    });
    words
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect()
}

/// Most memory of the container during one request, file cache left out.
struct Sampler(Arc<(AtomicBool, AtomicU64)>, thread::JoinHandle<()>);

impl Sampler {
    fn start() -> Self {
        let shared = Arc::new((AtomicBool::new(false), AtomicU64::new(0)));
        let own = shared.clone();
        let handle = thread::spawn(move || {
            while !own.0.load(Relaxed) {
                own.1.fetch_max(memory_in_use(), Relaxed);
                thread::sleep(Duration::from_millis(200));
            }
        });
        Self(shared, handle)
    }
    fn stop(self) -> u64 {
        self.0.0.store(true, Relaxed);
        let _ = self.1.join();
        self.0.1.load(Relaxed) >> 20
    }
}

/// Second and first generation of cgroups: an old NAS has the first.
fn memory_in_use() -> u64 {
    let read = |path: &str, names: [&str; 2]| -> Option<u64> {
        let text = fs::read_to_string(path).ok()?;
        let of = |name: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(name)?.trim().parse::<u64>().ok())
        };
        Some(of(names[0])? + of(names[1]).unwrap_or(0))
    };
    read("/sys/fs/cgroup/memory.stat", ["anon ", "shmem "])
        .or_else(|| {
            read(
                "/sys/fs/cgroup/memory/memory.stat",
                ["total_rss ", "total_shmem "],
            )
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn no_address_is_kept() {
        let text = "ERROR: 192.168.1.20 (2a01:e0a:1::5) https://r1.googlevideo.com/x?ip=1 HTTP Error 429: refused, version 2026.12.22.232701";
        let clean = clean(text);
        assert_eq!(
            clean,
            "ERROR: [adresse] [adresse] [lien] HTTP Error 429: refused, version 2026.12.22.232701"
        );
    }
}
