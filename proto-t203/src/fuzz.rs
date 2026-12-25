//! Measure 3: hostile WebM files. No panic, bounded memory, bounded time.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::growing::{Budget, Source};
use crate::webm::{Demuxer, with_webm_iterable};

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The system allocator, with the bytes in use counted.
pub struct Counting;

// SAFETY: every call goes unchanged to `System`; only counters are added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        PEAK.fetch_max(
            NOW.fetch_add(layout.size(), Relaxed) + layout.size(),
            Relaxed,
        );
        // SAFETY: same contract as the caller's.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Relaxed);
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(block, layout) }
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }
}

/// Element identifiers that open, nest or carry something in a WebM file.
const IDS: &[&[u8]] = &[
    b"\x1a\x45\xdf\xa3",
    b"\x18\x53\x80\x67",
    b"\x11\x4d\x9b\x74",
    b"\x15\x49\xa9\x66",
    b"\x16\x54\xae\x6b",
    b"\xae",
    b"\xe1",
    b"\x1c\x53\xbb\x6b",
    b"\xbb",
    b"\xb7",
    b"\x1f\x43\xb6\x75",
    b"\xe7",
    b"\xa3",
    b"\xa0",
    b"\xa1",
    b"\x12\x54\xc3\x67",
    b"\x73\x73",
    b"\x67\xc8",
    b"\x19\x41\xa4\x69",
    b"\x61\xa7",
    b"\x10\x43\xa7\x70",
    b"\x45\xb9",
    b"\xb6",
    b"\xec",
    b"\xbf",
    b"\x63\xa2",
    b"\x86",
    b"\x2a\xd7\xb1",
];
const SIZES: &[&[u8]] = &[
    b"\x01\xff\xff\xff\xff\xff\xff\xff",
    b"\x01\xff\xff\xff\xff\xff\xff\xfe",
    b"\x01\x00\x00\x00\x80\x00\x00\x00",
    b"\x01\x00\x00\x00\x00\x00\x00\x00",
    b"\x08\x7f\xff\xff\xff",
    b"\x10\x40\x00\x00",
    b"\xff",
    b"\x80",
    b"\x81",
    b"\x88",
];

fn mutate(random: &mut Random, original: &[u8]) -> Vec<u8> {
    let mut data = original.to_vec();
    // Most of the structure is in the first kilobytes.
    let near = |random: &mut Random, len: usize| {
        if random.next() & 3 == 0 {
            random.below(len.min(1500))
        } else {
            random.below(len)
        }
    };
    for _ in 0..=random.below(3) {
        let len = data.len();
        let at = near(random, len);
        match random.below(8) {
            0 => data[at] ^= 1 << random.below(8),
            1 => data[at] = random.next() as u8,
            2 => data.truncate(at.max(1)),
            3 => {
                let size = SIZES[random.below(SIZES.len())];
                let end = (at + size.len()).min(len);
                data[at..end].copy_from_slice(&size[..end - at]);
            }
            4 => {
                let mut element = IDS[random.below(IDS.len())].to_vec();
                element.extend_from_slice(SIZES[random.below(SIZES.len())]);
                let end = at
                    + if random.next() & 1 == 0 {
                        0
                    } else {
                        element.len().min(len - at)
                    };
                data.splice(at..end, element);
            }
            5 => {
                let end = (at + random.below(4000)).min(len);
                let piece = data[at..end].to_vec();
                let to = near(random, len);
                data.splice(to..to, piece);
            }
            6 => {
                let end = (at + random.below(300)).min(len);
                data.drain(at..end);
            }
            _ => {
                // The same element nested in itself, many times.
                let id = IDS[random.below(IDS.len())];
                let deep: Vec<u8> = (0..random.below(3000))
                    .flat_map(|_| [id, SIZES[0]].concat())
                    .collect();
                data.splice(at..at, deep);
            }
        }
        if data.is_empty() {
            data.push(0);
        }
    }
    data
}

/// Files made by hand, each against one limit.
fn by_hand(original: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let cluster = original
        .windows(4)
        .position(|w| w == b"\x1f\x43\xb6\x75")
        .unwrap_or(0);

    let filler = |bytes: usize| vec![0u8; bytes];
    let sized = |id: &[u8], body: Vec<u8>| {
        let size = (body.len() as u64 | 1 << 56).to_be_bytes();
        [id, &size, &body].concat()
    };
    let open = |id: &[u8]| [id, b"\x01\xff\xff\xff\xff\xff\xff\xff"].concat();
    let cues = |n: usize| {
        let point = b"\xbb\x8b\xb3\x81\x01\xb7\x86\xf7\x81\x01\xf1\x81\x05";
        sized(b"\x1c\x53\xbb\x6b", point.repeat(n))
    };
    let ebml = &original[..original
        .windows(4)
        .position(|w| w == b"\x18\x53\x80\x67")
        .unwrap_or(0)];
    let segment = open(b"\x18\x53\x80\x67");
    // Without its size, the segment does not bound what it holds.
    let start = ebml.len() + 4;
    let start = start + original[start].leading_zeros() as usize + 1;
    let head = [ebml, &segment, &original[start..cluster]].concat();
    let head = head.as_slice();
    vec![
        (
            "one block of 64 MB",
            [
                head,
                &open(b"\x1f\x43\xb6\x75"),
                b"\xe7\x81\x00",
                &sized(b"\xa3", filler(64 << 20)),
            ]
            .concat(),
        ),
        (
            "index of 5 million points",
            [ebml, &segment, &cues(5_000_000)].concat(),
        ),
        (
            "attachment of 64 MB",
            [
                ebml,
                &segment,
                &sized(
                    b"\x19\x41\xa4\x69",
                    sized(b"\x61\xa7", sized(b"\x46\x5c", filler(64 << 20))),
                ),
            ]
            .concat(),
        ),
        (
            "title of 64 MB",
            [
                ebml,
                &segment,
                &sized(b"\x15\x49\xa9\x66", sized(b"\x7b\xa9", filler(64 << 20))),
            ]
            .concat(),
        ),
        (
            "nested tags",
            [
                ebml,
                &segment,
                &open(b"\x12\x54\xc3\x67"),
                &open(b"\x73\x73"),
                &open(b"\x67\xc8").repeat(100_000),
            ]
            .concat(),
        ),
        (
            "nested chapters",
            [
                ebml,
                &segment,
                &open(b"\x10\x43\xa7\x70"),
                &open(b"\x45\xb9"),
                &open(b"\xb6").repeat(100_000),
            ]
            .concat(),
        ),
        (
            "empty clusters",
            [head, &sized(b"\x1f\x43\xb6\x75", vec![]).repeat(2_000_000)].concat(),
        ),
        (
            "cluster without block",
            [
                head,
                &open(b"\x1f\x43\xb6\x75"),
                b"\xe7\x81\x00",
                &sized(b"\xec", filler(64 << 20)),
            ]
            .concat(),
        ),
        (
            "tracks without end",
            [
                ebml,
                &segment,
                &sized(
                    b"\x16\x54\xae\x6b",
                    b"\xae\x83\xd7\x81\x01".repeat(2_000_000),
                ),
            ]
            .concat(),
        ),
        (
            "laced block",
            [
                head,
                &open(b"\x1f\x43\xb6\x75"),
                b"\xe7\x81\x00",
                b"\xa3\x85\x81\x00\x00\x02\xff",
            ]
            .concat(),
        ),
        (
            "short laced block",
            [
                head,
                &open(b"\x1f\x43\xb6\x75"),
                b"\xe7\x81\x00",
                b"\xa3\x84\x81\x00\x00\x02",
            ]
            .concat(),
        ),
        (
            "block of two bytes",
            [
                head,
                &open(b"\x1f\x43\xb6\x75"),
                b"\xe7\x81\x00",
                b"\xa3\x82\x81\x00",
            ]
            .concat(),
        ),
    ]
}

/// Reads everything, with seeks, as the program would.
fn with_symphonia(data: Vec<u8>, seeks: [i64; 4]) -> Result<()> {
    let mut demuxer = Demuxer::open(Cursor::new(data), None)?;
    for seek in seeks {
        for _ in 0..200 {
            let Ok(Some(_)) = demuxer.next() else { break };
            FRAMES.fetch_add(1, Relaxed);
        }
        let _ = demuxer.seek(seek);
    }
    while demuxer.next()?.is_some() {
        FRAMES.fetch_add(1, Relaxed);
    }
    Ok(())
}

fn with_fallback(data: Vec<u8>) -> Result<()> {
    let budget = Budget::default();
    budget.set(u64::MAX);
    with_webm_iterable(Source::new(Cursor::new(data), None, budget), |_, _| {
        FRAMES.fetch_add(1, Relaxed);
    })
}

#[derive(Default)]
struct Report {
    done: u64,
    refused: u64,
    frames: u64,
    panics: BTreeMap<String, u64>,
    memory: usize,
    slowest: Duration,
}

/// Packets read, whatever the end of the file.
static FRAMES: AtomicUsize = AtomicUsize::new(0);

static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

impl Report {
    fn trial(&mut self, name: &str, data: Vec<u8>, read: impl FnOnce(Vec<u8>) -> Result<()>) {
        let packets = FRAMES.load(Relaxed);
        let before = NOW.load(Relaxed);
        PEAK.store(before, Relaxed);
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| read(data)));
        let took = start.elapsed();
        let used = PEAK.load(Relaxed).saturating_sub(before);
        if !name.is_empty() {
            let end = match &result {
                Ok(Ok(())) => "read to the end".into(),
                Ok(Err(error)) => format!("{error:#}"),
                Err(_) => format!("PANIC {}", LAST_PANIC.lock().unwrap()),
            };
            println!("  {name}: {} KB, {took:?}, {end}", used / 1024);
        }
        self.done += 1;
        self.frames += (FRAMES.load(Relaxed) - packets) as u64;
        self.memory = self.memory.max(used);
        self.slowest = self.slowest.max(took);
        match result {
            Ok(Ok(())) => {}
            Ok(Err(_)) => self.refused += 1,
            Err(_) => {
                *self
                    .panics
                    .entry(LAST_PANIC.lock().unwrap().clone())
                    .or_default() += 1
            }
        }
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: {} files, {} refused, {} frames, {} panics, peak {} KB, slowest {:?}",
            self.done,
            self.refused,
            self.frames,
            self.panics.values().sum::<u64>(),
            self.memory / 1024,
            self.slowest
        );
        for (place, count) in &self.panics {
            println!("    {count} x {place}");
        }
    }
}

pub fn run(path: &Path, rounds: u64) -> Result<()> {
    std::panic::set_hook(Box::new(|info| {
        *LAST_PANIC.lock().unwrap() = info.location().map_or("?".into(), |l| {
            format!(
                "{}:{}",
                l.file().rsplit("src/").nth(1).unwrap_or("").to_owned()
                    + l.file().rsplit('/').next().unwrap_or(""),
                l.line()
            )
        });
    }));
    let original = std::fs::read(path)?;
    let (mut first, mut second) = (Report::default(), Report::default());
    println!("symphonia-format-mkv, by hand");
    for (name, data) in by_hand(&original) {
        first.trial(name, data, |d| {
            with_symphonia(d, [0, 5_000, 1_000, i64::MAX])
        });
    }
    first.print("by hand");
    println!("webm-iterable, by hand");
    for (name, data) in by_hand(&original) {
        second.trial(name, data, with_fallback);
    }
    second.print("by hand");
    let (mut first, mut second) = (Report::default(), Report::default());
    let mut random = Random(0x5bd1_e995_1234_5678);
    for number in 0..rounds {
        let data = mutate(&mut random, &original);
        let seeks = [0, 0, 0, 0].map(|_: i64| random.next() as i64 >> random.below(64));
        // Slower, and already judged: one file in ten.
        if number % 10 == 0 {
            second.trial("", data.clone(), with_fallback);
        }
        first.trial("", data, |d| with_symphonia(d, seeks));
    }
    first.print("symphonia-format-mkv, random");
    second.print("webm-iterable, random");
    Ok(())
}
