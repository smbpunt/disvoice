//! Measures 1, 2, 6 and 7: spaced requests, one JSON line per request.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::ids::{PlaylistId, SearchText, VideoId};
use crate::reason::{classify, error_line, read_info};
use crate::ytdlp::{Answer, Job, Tools};
use crate::{opus_toc, sound};

const LIMIT: Duration = Duration::from_secs(60);

pub fn run(
    tools: &Tools,
    kind: &str,
    list: &Path,
    out: &Path,
    pause: u64,
    bytes: u64,
) -> Result<()> {
    let text = fs::read_to_string(list).context("list")?;
    let mut file = OpenOptions::new().create(true).append(true).open(out)?;
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    for (index, line) in lines.enumerate() {
        if index > 0 {
            thread::sleep(Duration::from_secs(pause));
        }
        let (subject, _) = line.split_once('\t').unwrap_or((line, ""));
        let mut record = match kind {
            "search" => search(tools, subject)?,
            "describe" => describe(tools, subject)?,
            "reuse" => reuse(tools, subject)?,
            "list" => playlist(tools, subject)?,
            "sound" => sound_of(tools, subject, bytes)?,
            _ => bail!("unknown measure"),
        };
        record["kind"] = kind.into();
        record["subject"] = line.into();
        record["load"] = fs::read_to_string("/proc/loadavg")
            .unwrap_or_default()
            .trim()
            .into();
        writeln!(file, "{record}")?;
        println!("{}", summary(&record));
        if record["stop"] == true {
            bail!("YouTube refuses this address: stopped");
        }
    }
    Ok(())
}

fn summary(record: &Value) -> String {
    let mut short = record.clone();
    for key in ["results", "sizes", "warnings", "load", "info"] {
        short.as_object_mut().map(|o| o.remove(key));
    }
    short.to_string()
}

fn outcome(answer: &Answer) -> Value {
    let mut record = json!({ "ok": answer.ok, "ms": answer.took.as_millis() as u64 });
    if !answer.ok {
        failure(&mut record, &answer.stderr, answer.timed_out);
    }
    record["warnings"] = warnings(&answer.stderr).into();
    record
}

fn failure(record: &mut Value, stderr: &str, timed_out: bool) {
    let reason = classify(stderr, timed_out);
    record["reason"] = json!(reason);
    record["protocol"] = reason.protocol().into();
    record["error"] = json!(error_line(stderr));
    record["stop"] = reason.stops_everything().into();
}

fn warnings(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|l| l.starts_with("WARNING"))
        .map(|l| l.chars().take(300).collect())
        .collect()
}

fn entries(answer: &Answer) -> Value {
    let json: Value = serde_json::from_slice(&answer.stdout).unwrap_or_default();
    let fields = [
        "id",
        "title",
        "channel",
        "duration",
        "live_status",
        "availability",
    ];
    let of = |entry: &Value| -> Value {
        fields
            .iter()
            .map(|f| (f.to_string(), entry[f].clone()))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    json!({
        "title": json["title"], "count": json["playlist_count"],
        "entries": json["entries"].as_array().map(|all| all.iter().map(of).collect::<Vec<_>>()),
    })
}

fn search(tools: &Tools, text: &str) -> Result<Value> {
    let text = SearchText::parse(text)?;
    let answer = tools.text(&Job::Search(&text, 5), LIMIT)?;
    let mut record = outcome(&answer);
    record["results"] = entries(&answer);
    Ok(record)
}

fn playlist(tools: &Tools, id: &str) -> Result<Value> {
    let answer = tools.text(&Job::List(&PlaylistId::parse(id)?, 200), LIMIT)?;
    let mut record = outcome(&answer);
    record["results"] = entries(&answer);
    Ok(record)
}

fn describe(tools: &Tools, id: &str) -> Result<Value> {
    let answer = tools.text(&Job::Describe(&VideoId::parse(id)?), LIMIT)?;
    let info: Value = serde_json::from_slice(&answer.stdout).unwrap_or_default();
    let mut record = outcome(&answer);
    if let Err(reason) = read_info(&info, &answer.stderr, answer.timed_out) {
        record["ok"] = false.into();
        record["reason"] = json!(reason);
        record["protocol"] = reason.protocol().into();
        record["stop"] = reason.stops_everything().into();
    }
    record["json_bytes"] = answer.stdout.len().into();
    for field in [
        "duration",
        "live_status",
        "age_limit",
        "format_id",
        "availability",
        "language",
        "filesize",
    ] {
        record[field] = info[field].clone();
    }
    Ok(record)
}

/// Information first, then the sound from these information.
fn reuse(tools: &Tools, id: &str) -> Result<Value> {
    let answer = tools.text(&Job::Describe(&VideoId::parse(id)?), LIMIT)?;
    let mut record = outcome(&answer);
    if answer.ok {
        let path = tools.tmp.join("info.json");
        fs::write(&path, &answer.stdout)?;
        thread::sleep(Duration::from_secs(2));
        let running = tools.start(&Job::SoundFrom(&path))?;
        let started = running.started;
        let mut opened = sound::open(running, &tools.tmp.join("reuse.webm"), 2_000_000)?;
        let first = opened.first().map(|_| started.elapsed().as_millis() as u64);
        let stderr = opened.stop();
        record["second_ms"] = json!(first);
        if first.is_none() {
            failure(&mut record, &stderr, false);
        }
        fs::remove_file(path)?;
        fs::remove_file(tools.tmp.join("reuse.webm"))?;
    }
    Ok(record)
}

fn sound_of(tools: &Tools, id: &str, bytes: u64) -> Result<Value> {
    let path = tools.tmp.join("sound.webm");
    let running = tools.start(&Job::Sound(&VideoId::parse(id)?))?;
    let started = running.started;
    let mut opened = sound::open(running, &path, bytes)?;
    let mut stats = Stats::default();
    let mut first = None;
    let mut end = "limit";
    if let Ok(demuxer) = &mut opened.demuxer {
        loop {
            match demuxer.next() {
                Ok(Some(frame)) => {
                    first.get_or_insert_with(|| started.elapsed());
                    stats.add(frame.pts, &frame.data);
                }
                Ok(None) => break end = "complete",
                Err(_) => break,
            }
        }
    }
    let total = started.elapsed();
    let mut record = json!({
        "ok": first.is_some(), "first_ms": first.map(|f| f.as_millis() as u64),
        "total_ms": total.as_millis() as u64, "bytes": opened.shared.written(), "end": end,
    });
    match &opened.demuxer {
        Ok(d) => {
            record["channels"] = d.channels.into();
            record["container_ms"] = json!(d.duration);
        }
        Err(error) => record["demuxer"] = format!("{error:#}").into(),
    }
    // The process may still have its last words to say when it has failed.
    let status = if first.is_none() {
        opened.running.wait(LIMIT)
    } else {
        Some(true)
    };
    let stderr = opened.stop();
    if first.is_none() {
        failure(&mut record, &stderr, status.is_none());
    }
    record["info"] = stderr
        .lines()
        .find_map(|l| l.strip_prefix("INFO "))
        .and_then(|l| serde_json::from_str(l).ok())
        .unwrap_or_default();
    record["warnings"] = warnings(&stderr).into();
    stats.store(&mut record);
    fs::remove_file(path)?;
    Ok(record)
}

#[derive(Default)]
pub struct Stats {
    frames: u64,
    micros: BTreeMap<u32, u64>,
    sizes: BTreeMap<usize, u64>,
    stereo: u64,
    bad_toc: u64,
    irregular: u64,
    last: Option<i64>,
    configs: BTreeMap<u8, u64>,
    #[cfg(feature = "decode")]
    decoder: Option<opus::Decoder>,
    decoded: u64,
}

impl Stats {
    pub fn add(&mut self, pts: i64, data: &[u8]) {
        self.frames += 1;
        *self.sizes.entry(data.len()).or_default() += 1;
        *self
            .configs
            .entry(data.first().map_or(255, |b| b >> 3))
            .or_default() += 1;
        match opus_toc::read(data) {
            Some(toc) => {
                *self.micros.entry(toc.micros).or_default() += 1;
                self.stereo += u64::from(toc.stereo);
            }
            None => self.bad_toc += 1,
        }
        if self
            .last
            .is_some_and(|last| !(19..=21).contains(&(pts - last)))
        {
            self.irregular += 1;
        }
        self.last = Some(pts);
        self.decode(data);
    }

    #[cfg(feature = "decode")]
    fn decode(&mut self, data: &[u8]) {
        let decoder = self.decoder.get_or_insert_with(|| {
            opus::Decoder::new(48_000, opus::Channels::Stereo).expect("fixed parameters")
        });
        let mut pcm = [0i16; 5760 * 2];
        if decoder
            .decode(data, &mut pcm, false)
            .is_ok_and(|n| n == 960)
        {
            self.decoded += 1;
        }
    }

    #[cfg(not(feature = "decode"))]
    fn decode(&mut self, _data: &[u8]) {}

    pub fn store(&self, record: &mut Value) {
        record["frames"] = self.frames.into();
        record["micros"] = json!(self.micros);
        record["max"] = json!(self.sizes.keys().last());
        record["over_1000"] = self.sizes.range(1001..).map(|(_, n)| n).sum::<u64>().into();
        record["stereo"] = self.stereo.into();
        record["bad_toc"] = self.bad_toc.into();
        record["irregular"] = self.irregular.into();
        record["decoded_20ms"] = self.decoded.into();
        record["configs"] = json!(self.configs);
        record["sizes"] = json!(self.sizes);
    }
}

/// The two demuxers on one local file: same frames, and seeks.
pub fn compare(path: &Path) -> Result<()> {
    let mut ours = Vec::new();
    let mut demuxer = crate::webm::Demuxer::open(File::open(path)?, None)?;
    while let Ok(Some(frame)) = demuxer.next() {
        ours.push((frame.pts, frame.data));
    }
    let mut other = Vec::new();
    let end = crate::webm::with_webm_iterable(File::open(path)?, |pts, data| {
        other.push((pts, data.to_vec()))
    });
    let same = ours
        .iter()
        .zip(&other)
        .filter(|(a, b)| *a.1 == *b.1)
        .count();
    println!(
        "symphonia {} webm-iterable {} ({end:?}) identical {same}",
        ours.len(),
        other.len()
    );
    let last = ours.last().context("empty")?.0;
    let mut demuxer = crate::webm::Demuxer::open(File::open(path)?, None)?;
    let mut exact = 0;
    let mut slowest = Duration::ZERO;
    let targets: Vec<i64> = (0..200).map(|i| (i * 7919 * 13) % last).collect();
    for target in &targets {
        let start = std::time::Instant::now();
        let reached = demuxer.seek(*target)?;
        let frame = demuxer.next()?.context("nothing after the seek")?;
        slowest = slowest.max(start.elapsed());
        let expected = ours
            .iter()
            .find(|(pts, _)| pts + 20 >= *target)
            .context("target")?;
        exact += usize::from(
            frame.pts == reached
                && (frame.pts - target).abs() <= 21
                && ours.contains(&(frame.pts, frame.data)),
        );
        if (expected.0 - reached).abs() > 20 {
            println!("seek {target}: {reached}, expected {}", expected.0);
        }
    }
    println!(
        "seeks {exact}/{} right, slowest {slowest:?}, file {last} ms",
        targets.len()
    );
    Ok(())
}
