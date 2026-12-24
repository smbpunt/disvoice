//! T165 (c): first image of a still source, and gap while switching to
//! another source. No window, no capture: the source is synthetic, codecs
//! are the real ones, the network is not there (its delay adds up).

use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::time::{Duration, Instant};

use clap::Parser;
use disvoice_client_core::media::{
    EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder, VideoFrame,
};
use disvoice_platform::share::video_decoder;
use proto_t165::reduce::Reducer;
use proto_t165::{synth, wait_until};
use proto_t165_sys::stats::Samples;

#[derive(Parser)]
struct Args {
    #[arg(long, default_value_t = 30)]
    rounds: usize,
    #[arg(long)]
    not_real_time: bool,
}

#[cfg(target_os = "macos")]
fn encoder(real_time: bool) -> Box<dyn VideoEncoder> {
    use disvoice_platform::share::{Tuning, VtEncoder};
    Box::new(VtEncoder::tuned(Tuning {
        real_time,
        ..Tuning::default()
    }))
}

#[cfg(not(target_os = "macos"))]
fn encoder(_: bool) -> Box<dyn VideoEncoder> {
    disvoice_platform::share::video_encoder().expect("encoder")
}

/// What a viewer needs: a decoder, and the surface of the display (macOS).
fn show(decoder: &mut dyn VideoDecoder, data: &[u8]) -> Option<VideoFrame> {
    let frame = decoder.decode(data).ok().flatten()?;
    #[cfg(target_os = "macos")]
    std::hint::black_box(disvoice_platform::share::video_surface(&frame).expect("surface"));
    Some(frame)
}

fn target(definition: &str) -> EncoderTarget {
    let (bitrate_kbps, max_bitrate_kbps, frame_rate) = match definition {
        "light" => (800, 1_200, 15),
        _ => (4_000, 6_000, 30),
    };
    EncoderTarget {
        bitrate_kbps,
        max_bitrate_kbps,
        frame_rate,
    }
}

fn main() {
    let args = Args::parse();
    println!("{}", if args.not_real_time { "RealTime off" } else { "RealTime on (today)" });
    let cases = [
        ("1440p", FrameSize::QUAD_HD, None),
        ("1080p", FrameSize::FULL_HD, None),
        ("light", FrameSize::QUAD_HD, Some(FrameSize::new(960, 540).unwrap())),
    ];
    for (name, size, light) in cases {
        let source = synth::screen(size, 2);
        first_image(name, &source, light, &args);
    }
    lost_key(&args);
    for (name, to) in [
        ("1080p to 1080p, same size", FrameSize::FULL_HD),
        ("1080p to a window of 1280x800", FrameSize::new(1280, 800).unwrap()),
    ] {
        switch(name, to, &args);
    }
}

/// A source gave one image, long ago; someone starts to watch.
fn first_image(name: &str, source: &synth::Loop, light: Option<FrameSize>, args: &Args) {
    for warm in [false, true] {
        let (mut total, mut encode, mut decode) =
            (Samples::default(), Samples::default(), Samples::default());
        let mut kept = encoder(!args.not_real_time);
        kept.set_target(target(name)).unwrap();
        for round in 0..args.rounds {
            let last = source.frame(0, Duration::from_secs(round as u64));
            if warm {
                // Encoder kept at rest since an earlier image.
                let small = light.map(|size| Reducer::new(size_of(source), size).reduce(&last));
                let _ = kept.encode(small.as_ref().unwrap_or(&last), FrameKind::Delta);
            }
            std::thread::sleep(Duration::from_millis(400));
            let begin = Instant::now();
            let mut fresh = encoder(!args.not_real_time);
            let used: &mut dyn VideoEncoder = if warm { &mut *kept } else { &mut *fresh };
            used.set_target(target(name)).unwrap();
            let last = source.frame(0, Duration::from_secs(round as u64) + Duration::from_millis(500));
            let small = light.map(|size| Reducer::new(size_of(source), size).reduce(&last));
            let encoded = used
                .encode(small.as_ref().unwrap_or(&last), FrameKind::Key)
                .expect("encoding")
                .expect("an image");
            assert!(encoded.is_keyframe());
            encode.push(begin.elapsed());
            let opened = Instant::now();
            let mut decoder = video_decoder().expect("decoder");
            show(&mut *decoder, encoded.data()).expect("decoded");
            decode.push(opened.elapsed());
            total.push(begin.elapsed());
        }
        let kind = if warm { "encoder kept" } else { "encoder opened" };
        println!("first image, {name}, {kind}: total ms {}", total.line());
        println!("   reduce+encode ms {}", encode.line());
        println!("   open decoder+decode+surface ms {}", decode.line());
    }
}

fn size_of(source: &synth::Loop) -> FrameSize {
    source.size
}

/// The first key frame never arrives, nor any sign of it: only a later image
/// reveals it, the viewer then asks for a key frame. Compares when the still
/// image is given again. 40 ms are added for the request (one round trip).
fn lost_key(args: &Args) {
    let source = synth::screen(FrameSize::FULL_HD, 2);
    for (name, repeats) in [
        ("repeated every second", vec![1_000u64]),
        ("repeated after 100, 300 then 1000 ms", vec![100, 300, 1_000]),
    ] {
        let mut total = Samples::default();
        for _ in 0..args.rounds.min(10) {
            let begin = Instant::now();
            let mut encoder = encoder(!args.not_real_time);
            encoder.set_target(target("1080p")).unwrap();
            let mut decoder = video_decoder().unwrap();
            let still = |begin: Instant| source.frame(0, begin.elapsed());
            let _lost = encoder.encode(&still(begin), FrameKind::Key).unwrap();
            wait_until(begin + Duration::from_millis(repeats[0]));
            let repeated = encoder.encode(&still(begin), FrameKind::Delta).unwrap();
            assert!(repeated.is_some_and(|image| !image.is_keyframe()));
            std::thread::sleep(Duration::from_millis(40));
            let key = encoder.encode(&still(begin), FrameKind::Key).unwrap().unwrap();
            show(&mut *decoder, key.data()).expect("decoded");
            total.push(begin.elapsed());
        }
        println!("first key frame lost, still image {name}: total ms {}", total.line());
    }
}

/// Image on its way to an encoder, numbered by source.
struct Numbered {
    source: u32,
    captured: Instant,
    frame: VideoFrame,
}

/// Source B is open beside A (preview), then takes its place in the same
/// encoders. The gap is seen from the viewer: last image of A shown, first
/// image of B shown.
fn switch(name: &str, to: FrameSize, args: &Args) {
    let a = synth::screen(FrameSize::FULL_HD, 30);
    let still = synth::webcam(to, 2);
    let light = FrameSize::new(960, 540).unwrap();
    for (version, reduced) in [("full", None), ("light", Some(light))] {
        let (mut gap, mut from_click) = (Samples::default(), Samples::default());
        let mut mixed = 0;
        for _ in 0..args.rounds.min(15) {
            let (sender, frames) = sync_channel::<Numbered>(2);
            let (shown, seen) = channel::<(u32, Instant)>();
            let worker = std::thread::spawn({
                let real_time = !args.not_real_time;
                move || encode_and_show(frames, shown, reduced, real_time)
            });
            let start = Instant::now();
            let click = Duration::from_millis(700);
            let interval = Duration::from_nanos(1_000_000_000 / 30);
            let mut index = 0u32;
            while interval * index < click {
                wait_until(start + interval * index);
                let frame = a.frame(index as usize, start.elapsed());
                let _ = sender.try_send(Numbered { source: 0, captured: Instant::now(), frame });
                index += 1;
            }
            // Click on "Partager": B is still, only its last image exists.
            wait_until(start + click);
            let clicked = Instant::now();
            let frame = still.frame(0, start.elapsed());
            sender.send(Numbered { source: 1, captured: clicked, frame }).unwrap();
            drop(sender);
            worker.join().unwrap();
            let seen: Vec<(u32, Instant)> = seen.iter().collect();
            let first_b = seen.iter().position(|(source, _)| *source == 1).expect("source B shown");
            mixed += seen[first_b..].iter().filter(|(source, _)| *source == 0).count();
            gap.push(seen[first_b].1 - seen[first_b - 1].1);
            from_click.push(seen[first_b].1 - clicked);
        }
        println!("switch {name}, {version}: gap ms {}; from the click ms {}; images of A after B: {mixed}", gap.line(), from_click.line());
    }
}

fn encode_and_show(
    frames: Receiver<Numbered>,
    shown: Sender<(u32, Instant)>,
    reduced: Option<FrameSize>,
    real_time: bool,
) {
    let mut encoder = encoder(real_time);
    encoder
        .set_target(target(if reduced.is_some() { "light" } else { "1080p" }))
        .unwrap();
    let mut decoder = video_decoder().unwrap();
    let mut current = None;
    while let Ok(item) = frames.recv() {
        let size = item.frame.size();
        let small = reduced.map(|to| Reducer::new(size, size.fit_within(to)).reduce(&item.frame));
        // First image of a source: a key frame.
        let wanted = if current.replace(item.source) == Some(item.source) {
            FrameKind::Delta
        } else {
            FrameKind::Key
        };
        let encoded = encoder.encode(small.as_ref().unwrap_or(&item.frame), wanted);
        if let Ok(Some(encoded)) = encoded
            && show(&mut *decoder, encoded.data()).is_some()
        {
            let _ = shown.send((item.source, Instant::now()));
        }
        let _ = item.captured;
    }
}
