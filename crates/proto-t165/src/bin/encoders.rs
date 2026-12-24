//! T165 (b): four H.264 encodings at once (share 1440p60 and 540p15, webcam
//! 1080p30 and 360p15), and the reduction of the image by the processor.
//! No window, no capture, no camera. macOS and Windows.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use disvoice_client_core::media::{EncoderTarget, FrameKind, FrameSize, VideoFrame};
use disvoice_platform::share::{video_decoder, video_encoder};
use proto_t165::reduce::Reducer;
use proto_t165::{synth, wait_until};
use proto_t165_sys::stats::Samples;
use proto_t165_sys::usage::{Reading, memory_mib};

#[derive(Parser)]
struct Args {
    #[arg(long, default_value_t = 300)]
    seconds: u64,
    /// Which encodings run.
    #[arg(long, value_enum, default_value_t = Set::All)]
    set: Set,
    /// A key frame is asked of every encoder at this period, together.
    #[arg(long, default_value_t = 5)]
    key_every: u64,
    /// macOS: outputs come by callback, nobody waits for the image just given.
    #[arg(long)]
    pipelined: bool,
    /// macOS: `PrioritizeEncodingSpeedOverQuality`.
    #[arg(long)]
    speed: bool,
    /// macOS: `RealTime` left off.
    #[arg(long)]
    not_real_time: bool,
    /// macOS: light versions encoded by the processor.
    #[arg(long)]
    software_light: bool,
    /// macOS: "user initiated" priority for the encoding threads.
    #[arg(long)]
    hurry: bool,
    /// Size of the share.
    #[arg(long, default_value = "1440")]
    share_height: u32,
    /// Instead: size of the key frames, bitrate and fidelity of the light
    /// versions.
    #[arg(long)]
    quality: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Set {
    All,
    Full,
    Light,
    /// The share, full version alone.
    Share,
    /// Sources only, no encoder: cost of the bench itself.
    None,
}

fn target(bitrate_kbps: u32, max_bitrate_kbps: u32, frame_rate: u32) -> EncoderTarget {
    EncoderTarget {
        bitrate_kbps,
        max_bitrate_kbps,
        frame_rate,
    }
}

/// How the encoder is called.
#[derive(Clone, Copy, Debug)]
struct Mode {
    pipelined: bool,
    speed: bool,
    real_time: bool,
    software_light: bool,
}

struct Lane {
    mode: Mode,
    name: &'static str,
    target: EncoderTarget,
    /// Reduced to this size before encoding.
    reduced: Option<FrameSize>,
    frames: Receiver<Arc<(Instant, VideoFrame)>>,
    lost: Arc<AtomicU64>,
}

#[derive(Default)]
struct Report {
    encode: Samples,
    reduce: Samples,
    /// From the "capture" to the encoded image.
    delay: Samples,
    keys: Samples,
    bytes: u64,
    encoded: u64,
    skipped: u64,
    errors: u64,
}

/// Images given to a pipelined encoder and not returned yet, at most.
const IN_FLIGHT: usize = 4;

#[cfg(target_os = "macos")]
impl Lane {
    /// Same measures, without waiting for each image.
    fn run_pipelined(self, key_every: u64) -> (&'static str, EncoderTarget, u64, Report) {
        use disvoice_client_core::media::VideoEncoder as _;
        use disvoice_platform::share::{Output, Tuning, VtEncoder};
        use std::collections::BTreeMap;
        use std::sync::Mutex;
        let tuning = Tuning {
            real_time: self.mode.real_time,
            speed: self.mode.speed,
            hardware: !(self.mode.software_light && self.reduced.is_some()),
        };
        let (sender, outputs) = std::sync::mpsc::channel();
        let mut encoder = VtEncoder::pipelined(sender, tuning);
        encoder.set_target(self.target).expect("target");
        // Instants (capture, submission) of the images under way.
        let pending: Arc<Mutex<BTreeMap<u128, (Instant, Instant)>>> = Arc::default();
        let known = Arc::clone(&pending);
        let collector = std::thread::spawn(move || {
            let mut report = Report::default();
            while let Ok(output) = outputs.recv() {
                match output {
                    Output::Frame { data, keyframe, pts } => {
                        let mut known = known.lock().unwrap();
                        if let Some((captured, submitted)) = known.remove(&pts.as_micros()) {
                            report.encode.push(submitted.elapsed());
                            report.delay.push(captured.elapsed());
                        }
                        report.encoded += 1;
                        report.bytes += data.len() as u64;
                        if keyframe {
                            report.keys.push_value(data.len() as f64 / 1000.0);
                        }
                    }
                    Output::Dropped => {
                        report.skipped += 1;
                        known.lock().unwrap().pop_first();
                    }
                    Output::Failed(_) => report.errors += 1,
                }
            }
            report
        });
        let mut reducer: Option<Reducer> = None;
        let mut reduce = Samples::default();
        let mut submit = Samples::default();
        let mut next_key = Instant::now();
        while let Ok(item) = self.frames.recv() {
            let (captured, frame) = &*item;
            if pending.lock().unwrap().len() >= IN_FLIGHT {
                self.lost.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let reduced = self.reduced.map(|size| {
                let begin = Instant::now();
                let small = reducer
                    .get_or_insert_with(|| Reducer::new(frame.size(), size))
                    .reduce(frame);
                reduce.push(begin.elapsed());
                small
            });
            let wanted = if Instant::now() >= next_key {
                next_key += Duration::from_secs(key_every);
                FrameKind::Key
            } else {
                FrameKind::Delta
            };
            let begin = Instant::now();
            pending
                .lock()
                .unwrap()
                .insert(frame.timestamp().as_micros(), (*captured, begin));
            encoder
                .submit(reduced.as_ref().unwrap_or(frame), wanted)
                .expect("submission");
            submit.push(begin.elapsed());
        }
        drop(encoder);
        let mut report = collector.join().unwrap();
        report.reduce = reduce;
        println!("{} submission ms {}", self.name, submit.line());
        (self.name, self.target, self.lost.load(Ordering::Relaxed), report)
    }

    fn encoder(&self) -> Box<dyn disvoice_client_core::media::VideoEncoder> {
        use disvoice_platform::share::{Tuning, VtEncoder};
        Box::new(VtEncoder::tuned(Tuning {
            real_time: self.mode.real_time,
            speed: self.mode.speed,
            hardware: !(self.mode.software_light && self.reduced.is_some()),
        }))
    }
}

#[cfg(not(target_os = "macos"))]
impl Lane {
    fn run_pipelined(self, key_every: u64) -> (&'static str, EncoderTarget, u64, Report) {
        self.run(key_every)
    }

    fn encoder(&self) -> Box<dyn disvoice_client_core::media::VideoEncoder> {
        video_encoder().expect("encoder")
    }
}

impl Lane {
    fn run(self, key_every: u64) -> (&'static str, EncoderTarget, u64, Report) {
        let mut encoder = self.encoder();
        encoder.set_target(self.target).expect("target");
        let mut report = Report::default();
        let mut reducer: Option<Reducer> = None;
        let mut next_key = Instant::now();
        while let Ok(item) = self.frames.recv() {
            let (captured, frame) = &*item;
            let reduced = self.reduced.map(|size| {
                let begin = Instant::now();
                let small = reducer
                    .get_or_insert_with(|| Reducer::new(frame.size(), size))
                    .reduce(frame);
                report.reduce.push(begin.elapsed());
                small
            });
            let wanted = if Instant::now() >= next_key {
                next_key += Duration::from_secs(key_every);
                FrameKind::Key
            } else {
                FrameKind::Delta
            };
            let begin = Instant::now();
            match encoder.encode(reduced.as_ref().unwrap_or(frame), wanted) {
                Ok(Some(encoded)) => {
                    report.encode.push(begin.elapsed());
                    report.delay.push(captured.elapsed());
                    report.encoded += 1;
                    report.bytes += encoded.data().len() as u64;
                    if encoded.is_keyframe() {
                        report.keys.push_value(encoded.data().len() as f64 / 1000.0);
                    }
                }
                Ok(None) => report.skipped += 1,
                Err(error) => {
                    report.errors += 1;
                    eprintln!("{}: {error}", self.name);
                }
            }
        }
        let lost = self.lost.load(Ordering::Relaxed);
        (self.name, self.target, lost, report)
    }
}

type Outlet = (SyncSender<Arc<(Instant, VideoFrame)>>, Arc<AtomicU64>, u32);

/// Pushes the pictures at `rate`; each outlet takes one out of `n`.
fn source(pictures: &synth::Loop, rate: u32, seconds: u64, outlets: Vec<Outlet>) -> (u64, Samples) {
    let start = Instant::now();
    let mut late = Samples::default();
    let total = u64::from(rate) * seconds;
    for index in 0..total {
        let at = Duration::from_secs_f64(index as f64 / f64::from(rate));
        wait_until(start + at);
        late.push((start + at).elapsed());
        let item = Arc::new((Instant::now(), pictures.frame(index as usize, at)));
        for (outlet, lost, every) in &outlets {
            if index % u64::from(*every) == 0
                && let Err(TrySendError::Full(_)) = outlet.try_send(Arc::clone(&item))
            {
                lost.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    (total, late)
}

fn main() {
    let args = Args::parse();
    let light_share = FrameSize::new(960, 540).unwrap();
    let light_webcam = FrameSize::new(640, 360).unwrap();
    println!("computing the pictures");
    let height = args.share_height;
    let share = synth::screen(FrameSize::new(height * 16 / 9, height).expect("size"), 60);
    let webcam = synth::webcam(FrameSize::FULL_HD, 60);
    if args.quality {
        quality(&share, light_share);
        quality(&webcam, light_webcam);
        return;
    }
    let mode = Mode {
        pipelined: args.pipelined,
        speed: args.speed,
        real_time: !args.not_real_time,
        software_light: args.software_light,
    };
    println!("{mode:?}");
    let mut lanes = Vec::new();
    let mut outlets: [Vec<Outlet>; 2] = Default::default();
    let mut add = |name, wanted: bool, target, reduced, source: usize, every| {
        if wanted {
            let (sender, frames) = sync_channel(2);
            let lost = Arc::new(AtomicU64::new(0));
            outlets[source].push((sender, Arc::clone(&lost), every));
            lanes.push(Lane {
                mode,
                name,
                target,
                reduced,
                frames,
                lost,
            });
        }
    };
    let set = args.set;
    let full = matches!(set, Set::All | Set::Full);
    let light = matches!(set, Set::All | Set::Light);
    add("share 1440p60", full || set == Set::Share, target(6_000, 8_000, 60), None, 0, 1);
    add("share 540p15", light, target(800, 1_200, 15), Some(light_share), 0, 4);
    add("webcam 1080p30", full, target(3_000, 3_000, 30), None, 1, 1);
    add("webcam 360p15", light, target(300, 500, 15), Some(light_webcam), 1, 2);
    let before = Reading::now();
    let memory = memory_mib();
    let seconds = args.seconds;
    let workers: Vec<_> = lanes
        .into_iter()
        .map(|lane| std::thread::spawn(move || {
            if args.hurry {
                proto_t165_sys::usage::hurry(false);
            }
            if lane.mode.pipelined {
                lane.run_pipelined(args.key_every)
            } else {
                lane.run(args.key_every)
            }
        }))
        .collect();
    let [to_share, to_webcam] = outlets;
    std::thread::scope(|scope| {
        let first = scope.spawn(|| source(&share, 60, seconds, to_share));
        let second = scope.spawn(|| source(&webcam, 30, seconds, to_webcam));
        for (name, handle) in [("share", first), ("webcam", second)] {
            let (pushed, late) = handle.join().unwrap();
            println!("source {name}: {pushed} pictures; lateness ms {}", late.line());
        }
    });
    let (process, machine) = before.since();
    for worker in workers {
        let (name, target, lost, report) = worker.join().unwrap();
        let fps = report.encoded as f64 / seconds as f64;
        println!(
            "{name}: {} encoded ({fps:.2}/s of {}), {} skipped by the encoder, {lost} lost before it, {} errors",
            report.encoded, target.frame_rate, report.skipped, report.errors
        );
        println!("  encode ms  {}", report.encode.line());
        println!("  delay ms   {}", report.delay.line());
        if !report.reduce.is_empty() {
            println!("  reduce ms  {}", report.reduce.line());
        }
        println!(
            "  {:.0} kbit/s for {}; key frames kB {}",
            report.bytes as f64 * 8.0 / 1000.0 / seconds as f64,
            target.bitrate_kbps,
            report.keys.line()
        );
    }
    println!(
        "process {process:.1} % of a core; machine {machine:.1} % busy; memory {memory:.0} -> {:.0} MiB",
        memory_mib()
    );
}

/// Light versions at several bitrates: rate obtained, key frame, PSNR.
fn quality(source: &synth::Loop, size: FrameSize) {
    let mut reducer = Reducer::new(source.size, size);
    for bitrate in [200, 300, 500, 800, 1_200] {
        let mut encoder = video_encoder().expect("encoder");
        let mut decoder = video_decoder().expect("decoder");
        encoder.set_target(target(bitrate, bitrate * 3 / 2, 15)).expect("target");
        let (mut bytes, mut key, mut psnr, mut skipped) = (0, 0, Samples::default(), 0);
        for index in 0..300 {
            let at = Duration::from_secs_f64(index as f64 / 15.0);
            // One picture out of four or two, as on the wire.
            let step = if source.size == FrameSize::QUAD_HD { 4 } else { 2 };
            let small = reducer.reduce(&source.frame(index * step, at));
            let wanted = if index == 0 { FrameKind::Key } else { FrameKind::Delta };
            let Some(encoded) = encoder.encode(&small, wanted).expect("encoding") else {
                skipped += 1;
                continue;
            };
            if index == 0 {
                key = encoded.data().len();
            }
            bytes += encoded.data().len();
            if let Some(decoded) = decoder.decode(encoded.data()).expect("decoding") {
                psnr.push_value(luma_psnr(&small, &decoded));
            }
        }
        println!(
            "{}x{} at {bitrate} kbit/s: {:.0} kbit/s, first key frame {:.1} kB, {skipped} skipped, luma PSNR dB p5={:.1} p50={:.1}",
            size.width(),
            size.height(),
            bytes as f64 * 8.0 / 1000.0 / 20.0,
            key as f64 / 1000.0,
            psnr.at(5.0),
            psnr.at(50.0)
        );
    }
}

fn luma_psnr(a: &VideoFrame, b: &VideoFrame) -> f64 {
    use disvoice_client_core::media::ColorRange;
    let full = |frame: &VideoFrame, v: u8| match frame.range() {
        ColorRange::Full => f64::from(v),
        ColorRange::Limited => (f64::from(v) - 16.0) * 255.0 / 219.0,
    };
    let sum: f64 = a
        .luma()
        .iter()
        .zip(b.luma())
        .map(|(x, y)| (full(a, *x) - full(b, *y)).powi(2))
        .sum();
    10.0 * (255.0 * 255.0 / (sum / a.luma().len() as f64)).log10()
}
