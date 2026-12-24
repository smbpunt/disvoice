//! T165 (b): cost of the reduction alone, back to back then paced like a
//! light version (a thread that sleeps most of the time is put by macOS on a
//! slow core).

use std::time::{Duration, Instant};

use disvoice_client_core::media::{FrameSize, VideoFrame};
use proto_t165::reduce::Reducer;
use proto_t165::{synth, wait_until};
use proto_t165_sys::stats::Samples;
use proto_t165_sys::usage::hurry;

fn main() {
    for class in ["default", "user initiated", "user interactive"] {
        println!("== priority: {class}");
        std::thread::spawn(move || {
            match class {
                "user initiated" => hurry(false),
                "user interactive" => hurry(true),
                _ => {}
            }
            cases();
        })
        .join()
        .unwrap();
    }
}

fn cases() {
    let cases = [
        ("1440p to 540p", synth::screen(FrameSize::QUAD_HD, 8), (960, 540)),
        ("1080p to 540p", synth::screen(FrameSize::FULL_HD, 8), (960, 540)),
        ("1080p to 360p", synth::webcam(FrameSize::FULL_HD, 8), (640, 360)),
        ("720p to 360p", synth::webcam(FrameSize::new(1280, 720).unwrap(), 8), (640, 360)),
    ];
    for (name, source, (width, height)) in cases {
        let target = FrameSize::new(width, height).unwrap();
        let frames: Vec<VideoFrame> = (0..8).map(|i| source.frame(i, Duration::ZERO)).collect();
        let mut reducer = Reducer::new(source.size, target);
        let mut run = |paced: bool| {
            let mut samples = Samples::default();
            let start = Instant::now();
            for index in 0..150u32 {
                if paced {
                    wait_until(start + Duration::from_millis(67) * index);
                }
                let begin = Instant::now();
                std::hint::black_box(reducer.reduce(&frames[index as usize % 8]));
                samples.push(begin.elapsed());
            }
            samples
        };
        println!("{name} back to back ms {}", run(false).line());
        println!("{name} paced ms        {}", run(true).line());
    }
}
