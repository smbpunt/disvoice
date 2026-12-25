//! Load of the viewer side, run by hand (T182): several shares decoded at the
//! same time by the real codec of the system, then copied into its display
//! buffers, like the decoding threads of the client. No window, no capture, no
//! network: the pictures are made up, the H.264 is real.
//!
//! ```text
//! cargo test --release -p disvoice-platform --features share \
//!     --test decode_load -- --ignored --nocapture
//! ```
//!
//! `DISVOICE_DECODE_SECONDS` sets the duration of each measure (20 s by
//! default). The processor time is that of the process, plus that of the
//! decoding service of the system where it has one (macOS), which also works
//! for the other applications.

#![cfg(all(feature = "share", any(target_os = "macos", windows)))]

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::media::{
    ColorRange, DisplayBuffer, EncoderTarget, FrameKind, FrameSize, VideoCodecs, VideoFrame,
};
use disvoice_platform::share::SystemShare;

/// Pictures of the loop that each share plays.
const LOOP: u32 = 120;

/// Display buffers of a video, used in turn as in the client.
const BUFFERS: usize = 4;

/// Scrolling lines of made-up text, on every third of which a square moves.
fn picture(size: FrameSize, index: u32, frame_rate: u32) -> VideoFrame {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let step = index as usize * 4;
    let mut data = vec![128u8; size.nv12_len()];
    for (y, row) in data[..width * height].chunks_exact_mut(width).enumerate() {
        let line = y + step;
        for (x, pixel) in row.iter_mut().enumerate() {
            let glyph = (x / 9 * 31 + line / 20 * 17) % 251;
            let ink = line % 20 > 5 && (glyph >> (x % 9).min(7)) & 1 == 1;
            let square = y < height / 3 && (step * 2..step * 2 + height / 3).contains(&x);
            *pixel = match (square, ink) {
                (true, _) => (x * 3 + y * 5 + step) as u8 / 2 + 60,
                (false, true) => 40,
                (false, false) => 235,
            };
        }
    }
    let at = Duration::from_secs(1) * index / frame_rate;
    VideoFrame::new(size, ColorRange::Full, at, data).unwrap()
}

/// The loop, encoded by the system.
fn encoded(size: FrameSize, frame_rate: u32, kbps: u32) -> Vec<Vec<u8>> {
    let mut encoder = SystemShare::new().encoder().unwrap();
    encoder
        .set_target(EncoderTarget {
            bitrate_kbps: kbps,
            max_bitrate_kbps: kbps * 3 / 2,
            frame_rate,
        })
        .unwrap();
    let mut pictures = Vec::new();
    for index in 0..LOOP {
        let wanted = if index == 0 {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        let encoded = encoder
            .encode(&picture(size, index, frame_rate), wanted)
            .unwrap();
        pictures.extend(encoded.map(|encoded| encoded.data().to_vec()));
    }
    pictures
}

/// What a decoding thread did.
struct Played {
    pictures: u64,
    /// Pictures shown after the next one was due.
    late: u64,
    /// Time of each picture, decoded and copied.
    times: Vec<Duration>,
}

/// Decodes the loop at its rate until `end`, as a decoding thread does.
fn play(pictures: &[Vec<u8>], size: FrameSize, frame_rate: u32, end: Instant) -> Played {
    let system = SystemShare::new();
    let mut decoder = system.decoder().unwrap();
    let mut buffers: Vec<Option<Arc<dyn DisplayBuffer>>> = (0..BUFFERS)
        .map(|_| system.display_buffer(size).unwrap())
        .collect();
    let interval = Duration::from_secs(1) / frame_rate;
    let mut due = Instant::now();
    let mut played = Played {
        pictures: 0,
        late: 0,
        times: Vec::new(),
    };
    for (index, data) in pictures.iter().cycle().enumerate() {
        if due >= end {
            break;
        }
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        let started = Instant::now();
        let frame = decoder.decode(data).unwrap();
        if let (Some(frame), Some(buffer)) = (&frame, &mut buffers[index % BUFFERS]) {
            Arc::get_mut(buffer).unwrap().fill(frame).unwrap();
        }
        played.times.push(started.elapsed());
        played.pictures += u64::from(frame.is_some());
        due += interval;
        played.late += u64::from(Instant::now() > due);
    }
    played
}

/// Processor time of these processes, in seconds (`ps`).
#[cfg(target_os = "macos")]
fn processor_seconds() -> [f64; 2] {
    let output = std::process::Command::new("ps")
        .args(["-axo", "pid=,time=,comm="])
        .output()
        .unwrap();
    let mut used = [0.0; 2];
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(time), Some(name)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let clock = time.split(':').fold(0.0, |total, field| {
            total * 60.0 + field.parse::<f64>().unwrap_or(0.0)
        });
        if pid == std::process::id().to_string() {
            used[0] += clock;
        } else if name.ends_with("VTDecoderXPCService") {
            used[1] += clock;
        }
    }
    used
}

/// Not read on this system.
#[cfg(windows)]
fn processor_seconds() -> [f64; 2] {
    [0.0; 2]
}

/// Plays `shares` of these at the same time and prints what it costs; every
/// picture must be decoded.
fn measure(shares: u32, size: FrameSize, frame_rate: u32, kbps: u32) {
    let seconds = std::env::var("DISVOICE_DECODE_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let pictures = encoded(size, frame_rate, kbps);
    let bytes: usize = pictures.iter().map(Vec::len).sum();
    let sent_kbps = bytes as f64 * 8.0 * f64::from(frame_rate) / pictures.len() as f64 / 1e3;
    let before = processor_seconds();
    let started = Instant::now();
    let end = started + Duration::from_secs(seconds);
    let played: Vec<Played> = std::thread::scope(|scope| {
        let play = |_| scope.spawn(|| play(&pictures, size, frame_rate, end));
        let threads: Vec<_> = (0..shares).map(play).collect();
        threads.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let elapsed = started.elapsed().as_secs_f64();
    let after = processor_seconds();
    let [own, service] = [0, 1].map(|index| (after[index] - before[index]) * 100.0 / elapsed);
    let mut times: Vec<Duration> = played.iter().flat_map(|one| one.times.clone()).collect();
    times.sort_unstable();
    let at = |percent: usize| times[(times.len() - 1) * percent / 100].as_secs_f64() * 1e3;
    let total: u64 = played.iter().map(|one| one.pictures).sum();
    let late: u64 = played.iter().map(|one| one.late).sum();
    println!(
        "T182_DECODE {shares} x {}x{} at {frame_rate}, {sent_kbps:.0} kbit/s each, {elapsed:.0} s: \
         {total} pictures, {late} late; decode and copy median {:.1} ms, p95 {:.1} ms, max {:.1} ms; \
         process {own:.0} %, decoding service {service:.0} % of a core",
        size.width(),
        size.height(),
        at(50),
        at(95),
        at(100),
    );
    assert_eq!(total, times.len() as u64, "every picture is decoded");
}

#[test]
#[ignore = "bench of a few minutes, run by hand on a quiet machine"]
fn several_shares_decoded_together() {
    let full_hd = FrameSize::new(1920, 1080).unwrap();
    for (shares, size, frame_rate, kbps) in [
        (1, full_hd, 30, 4_000),
        (3, full_hd, 30, 4_000),
        (3, full_hd, 60, 6_000),
        (1, FrameSize::QUAD_HD, 60, 8_000),
        (3, FrameSize::QUAD_HD, 60, 8_000),
        (3, FrameSize::new(960, 540).unwrap(), 15, 800),
    ] {
        measure(shares, size, frame_rate, kbps);
    }
}
