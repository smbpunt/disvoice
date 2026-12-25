//! Measure 5: five downloads and three searches at the same time, then
//! downloads killed in the middle. Memory is read from the cgroup.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::ids::{SearchText, VideoId};
use crate::ytdlp::{Job, Tools};
use crate::{kit, sound};

fn cgroup(name: &str) -> String {
    let text = fs::read_to_string(Path::new("/sys/fs/cgroup").join(name)).unwrap_or_default();
    text.trim().into()
}

fn mega(name: &str) -> u64 {
    cgroup(name).parse::<u64>().unwrap_or(0) >> 20
}

/// Name and parent of every process of the container.
pub fn processes() -> Vec<String> {
    let mut all = Vec::new();
    for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        let field = |name: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name))
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        if entry.file_name().to_string_lossy().parse::<u32>().is_ok() && !status.is_empty() {
            all.push(format!(
                "{} {} parent {}",
                field("Name:"),
                field("State:"),
                field("PPid:")
            ));
        }
    }
    all
}

pub fn run(tools: &Tools, list: &Path) -> Result<()> {
    let text = fs::read_to_string(list)?;
    let ids: Vec<VideoId> = text
        .lines()
        .filter_map(|l| VideoId::parse(l.split('\t').next()?).ok())
        .take(5)
        .collect();
    println!(
        "before: {} MB, {} processes",
        mega("memory.current"),
        processes().len()
    );
    let start = Instant::now();
    thread::scope(|scope| {
        for (n, id) in ids.iter().enumerate() {
            scope.spawn(move || {
                let run = || -> Result<_> {
                    let running = tools.start(&Job::Sound(id))?;
                    let path = tools.tmp.join(format!("load-{n}.webm"));
                    let mut opened = sound::open(running, &path, 200 << 20)?;
                    let mut frames = 0u64;
                    let first = opened.first().map(|_| start.elapsed());
                    while let Ok(demuxer) = &mut opened.demuxer {
                        // The end of a whole file is an error too: its size is not known.
                        if !matches!(demuxer.next(), Ok(Some(_))) {
                            break;
                        }
                        frames += 1;
                    }
                    let bytes = opened.shared.written();
                    let said = opened.stop();
                    fs::remove_file(path)?;
                    Ok((
                        first,
                        frames,
                        bytes >> 20,
                        start.elapsed(),
                        crate::reason::error_line(&said).map(str::to_owned),
                    ))
                };
                println!("download {n}: {:?}", run());
            });
        }
        for text in ["jazz piano", "chanson française", "techno mix"] {
            scope.spawn(move || {
                let text = SearchText::parse(text).expect("fixed text");
                let answer = tools.text(&Job::Search(&text, 5), Duration::from_secs(60));
                println!("search: {:?}", answer.map(|a| (a.ok, a.took)));
            });
        }
        scope.spawn(|| {
            let (mut most, mut tmp, mut memory) = (0, 0, 0);
            while start.elapsed() < Duration::from_secs(15) {
                memory = memory.max(kit::memory_in_use());
                most = most.max(processes().len());
                tmp = tmp.max(fs::read_dir(&tools.tmp).map_or(0, |d| d.count()));
                thread::sleep(Duration::from_millis(100));
            }
            println!("most processes at once {most}, files in the work folder {tmp}, memory without file cache {} MB", memory >> 20);
        });
    });
    println!(
        "peak {} MB, now {} MB, stat:",
        mega("memory.peak"),
        mega("memory.current")
    );
    for line in cgroup("memory.stat").lines().filter(|l| {
        ["anon ", "file ", "shmem "]
            .iter()
            .any(|p| l.starts_with(p))
    }) {
        println!("  {line}");
    }
    println!("events: {}", cgroup("memory.events").replace('\n', ", "));
    thread::sleep(Duration::from_secs(15));
    kills(tools, &ids)
}

/// Killed at several moments, solver running or not: nothing may stay.
fn kills(tools: &Tools, ids: &[VideoId]) -> Result<()> {
    for (id, after) in ids.iter().zip([300, 1500, 2500, 3500, 5000]) {
        let running = tools.start(&Job::Sound(id))?;
        thread::sleep(Duration::from_millis(after));
        let during = processes().len();
        drop(running);
        thread::sleep(Duration::from_millis(200));
        println!(
            "killed after {after} ms: {during} processes, then {:?}",
            processes()
        );
        thread::sleep(Duration::from_secs(10));
    }
    Ok(())
}
