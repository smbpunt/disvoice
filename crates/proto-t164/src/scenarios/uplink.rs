//! Point (c): the sender only sent its light version for a while, then the
//! full one is wanted on a limited upstream link.

use std::time::Duration;

use super::{Person, SHARE_SOUND, Target, stream};
use crate::generator::{Media, Role, VideoSpec};
use crate::picture::now_us;
use crate::shaper::LinkProfile;
use crate::signal::{Plane, ViewRequest};

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, default_value_t = 6000)]
    pub up_kbps: u32,
    /// Time in light version, in seconds.
    #[arg(long, default_value_t = 30)]
    pub light_seconds: u64,
    #[arg(long, default_value_t = 20)]
    pub full_seconds: u64,
    /// Desired bitrate given to `set_bitrate` during the light phase; 0:
    /// `set_bitrate` is never called.
    #[arg(long, default_value_t = 1000)]
    pub desired_light: u32,
    /// Desired bitrate once the full version is wanted; 0: never called.
    #[arg(long, default_value_t = 6300)]
    pub desired_full: u32,
    /// Minimum (padding) once the full version is wanted.
    #[arg(long, default_value_t = 0)]
    pub minimum_full: u32,
    /// The full version starts at this bitrate and climbs by steps.
    #[arg(long)]
    pub ramp_from: Option<u32>,
    /// Asks str0m for a new probe this often after the switch, in
    /// milliseconds: the desired bitrate goes down for an instant.
    #[arg(long)]
    pub probe_ms: Option<u64>,
    /// Queue of the bottleneck.
    #[arg(long, default_value_t = 200)]
    pub queue_ms: u32,
}

fn adaptive(role: Role, ramp_from: Option<u32>) -> Media {
    let (size, fps, kbps) = if role == Role::ShareFull {
        ((1920, 1080), 30, 6000)
    } else {
        ((960, 540), 15, 800)
    };
    Media::Video(VideoSpec {
        size,
        fps,
        kbps,
        keyframe_weight: 8,
        adaptive: true,
        ramp_from,
    })
}

pub async fn run(args: Args) -> anyhow::Result<()> {
    let mut sender = Person::join(&args.target, 1, Plane::Screen).await?;
    let mut viewer = Person::join(&args.target, 2, Plane::Screen).await?;
    let up = LinkProfile {
        queue_ms: args.queue_ms,
        ..LinkProfile::bottleneck(args.up_kbps)
    };
    let down = LinkProfile {
        delay_ms: 10,
        ..LinkProfile::default()
    };
    sender.client.set_link(up, down);
    sender
        .open(vec![Role::ShareFull, Role::ShareLight, Role::ShareAudio])
        .await?;
    viewer.open(vec![Role::View(0), Role::ViewAudio(0)]).await?;
    sender.client.connected().await?;
    viewer.client.connected().await?;
    if args.desired_light > 0 {
        sender.client.set_bitrate(0, args.desired_light);
    }
    sender
        .client
        .publish(Role::ShareLight, Some(adaptive(Role::ShareLight, None)));
    sender.client.publish(Role::ShareAudio, Some(SHARE_SOUND));
    let view = |light: bool| ViewRequest {
        slot: 0,
        mark: 1,
        stream: stream(1, false, light),
    };
    viewer.watch(vec![view(true)]).await?;
    tokio::time::sleep(Duration::from_secs(args.light_seconds)).await;
    let switched = now_us();
    let dropped = sender.client.log().dropped.0;
    if args.desired_full > 0 {
        sender
            .client
            .set_bitrate(args.minimum_full, args.desired_full);
    }
    sender.client.publish(
        Role::ShareFull,
        Some(adaptive(Role::ShareFull, args.ramp_from)),
    );
    viewer.watch(vec![view(false)]).await?;
    pass(&args, &sender, 2).await;
    sender.client.publish(Role::ShareLight, None);
    pass(&args, &sender, args.full_seconds - 2).await;
    report(&args, &sender, &viewer, switched, dropped);
    Ok(())
}

/// Waits, with the repeated probes if they are asked.
async fn pass(args: &Args, sender: &Person, seconds: u64) {
    let end = tokio::time::Instant::now() + Duration::from_secs(seconds);
    while let Some(interval) = args.probe_ms {
        let next = tokio::time::Instant::now() + Duration::from_millis(interval);
        if next >= end {
            break;
        }
        tokio::time::sleep_until(next).await;
        sender.client.set_bitrate(0, 500);
        tokio::time::sleep(Duration::from_millis(10)).await;
        sender
            .client
            .set_bitrate(args.minimum_full, args.desired_full);
    }
    tokio::time::sleep_until(end).await;
}

fn report(args: &Args, sender: &Person, viewer: &Person, switched: u64, dropped: u64) {
    let sender_log = sender.client.log();
    let log = viewer.client.log();
    let full: Vec<_> = log
        .arrivals
        .iter()
        .filter(|arrival| arrival.header.track == Role::ShareFull.track() && arrival.shown)
        .collect();
    let rate = |from: f64, to: f64| -> f64 {
        let window = switched + (from * 1e6) as u64..switched + (to * 1e6) as u64;
        let bytes: u64 = full
            .iter()
            .filter(|arrival| window.contains(&arrival.at_us))
            .map(|arrival| u64::from(arrival.bytes))
            .sum();
        bytes as f64 * 8.0 / 1000.0 / (to - from)
    };
    // The encoder leaves 15 % of the estimate, headers take 3 % more.
    let goal = f64::from(args.up_kbps.min(7300)) * 0.82;
    let goal = goal.min(6000.0);
    let steady = rate(args.full_seconds as f64 - 8.0, args.full_seconds as f64);
    let reached = |target: f64| {
        (0..args.full_seconds * 4)
            .map(|step| step as f64 / 4.0)
            .find(|from| rate(*from, from + 0.75) >= target)
    };
    let first = full
        .first()
        .map(|arrival| (arrival.at_us - switched) as f64 / 1000.0);
    println!(
        "UPLINK {} kbit/s (light {} s, desired {} then {}, minimum {}) | first full picture {:.0} ms | 90 % of the possible {goal:.0} kbit/s after {:?} s | steady {steady:.0} kbit/s, 90 % of it after {:?} s | dropped by the link after the switch {}, key frames asked {}",
        args.up_kbps,
        args.light_seconds,
        args.desired_light,
        args.desired_full,
        args.minimum_full,
        first.unwrap_or(f64::NAN),
        reached(goal * 0.9),
        reached(steady * 0.9),
        sender_log.dropped.0 - dropped,
        log.asked.len(),
    );
    let series: Vec<String> = (0..args.full_seconds)
        .map(|second| format!("{:.0}", rate(second as f64, second as f64 + 1.0)))
        .collect();
    println!("  received per second: {}", series.join(" "));
    let estimates = &sender_log.estimates;
    let at = |second: f64| {
        let limit = (switched as f64 + second * 1e6) as u64;
        let found = estimates.iter().rev().find(|(time, _)| *time <= limit);
        found.map_or(0, |(_, kbps)| *kbps)
    };
    let series: Vec<String> = (-3..args.full_seconds as i64)
        .map(|second| at(second as f64).to_string())
        .collect();
    println!("  estimate from 3 s before: {}", series.join(" "));
}
