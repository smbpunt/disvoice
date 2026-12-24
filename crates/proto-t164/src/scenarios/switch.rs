//! Point (b): SDP sizes, version changes and source changes on one slot.

use std::time::Duration;

use super::{Person, SHARE_SOUND, Target, spread, stream, video};
use crate::generator::{Arrival, Media, Role};
use crate::picture::now_us;
use crate::shaper::LinkProfile;
use crate::signal::{Plane, Stream, ViewRequest};

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, default_value_t = 100)]
    pub changes: u32,
    /// Link towards the viewer.
    #[arg(long, default_value_t = 0)]
    pub down_kbps: u32,
    #[arg(long, default_value_t = 200)]
    pub queue_ms: u32,
    #[arg(long, default_value_t = 0)]
    pub delay_ms: u32,
    #[arg(long, default_value_t = 100)]
    pub jitter_ms: u32,
    #[arg(long)]
    pub reorder: bool,
    #[arg(long, default_value_t = 0)]
    pub loss_permille: u32,
    /// Size of a key frame, in average pictures.
    #[arg(long, default_value_t = 8)]
    pub keyframe_weight: u32,
    /// Other viewers of the same streams, who change nothing.
    #[arg(long, default_value_t = 3)]
    pub others: u32,
}

const VIEWER: u32 = 20;

pub async fn run(args: Args) -> anyhow::Result<()> {
    let mut people = Vec::new();
    for user in 1..=2 {
        let mut person = Person::join(&args.target, user, Plane::Screen).await?;
        person
            .open(vec![Role::ShareFull, Role::ShareLight, Role::ShareAudio])
            .await?;
        person.client.connected().await?;
        for role in [Role::ShareFull, Role::ShareLight] {
            let mut media = video(role);
            if let Media::Video(spec) = &mut media {
                spec.keyframe_weight = args.keyframe_weight;
            }
            person.client.publish(role, Some(media));
        }
        person.client.publish(Role::ShareAudio, Some(SHARE_SOUND));
        people.push(person);
    }
    for user in 30..30 + args.others {
        let mut person = Person::join(&args.target, user, Plane::Screen).await?;
        let roles = (0..2).flat_map(|slot| [Role::View(slot), Role::ViewAudio(slot)]);
        person.open(roles.collect()).await?;
        person.client.connected().await?;
        let view = |slot: u8| ViewRequest {
            slot,
            mark: 1,
            stream: stream(u32::from(slot) + 1, false, false),
        };
        person.watch(vec![view(0), view(1)]).await?;
        people.push(person);
    }
    let mut viewer = Person::join(&args.target, VIEWER, Plane::Screen).await?;
    // The 27 lines, group by group, as the client will do.
    viewer
        .open(vec![Role::ShareFull, Role::ShareLight, Role::ShareAudio])
        .await?;
    viewer
        .open(vec![Role::WebcamFull, Role::WebcamLight])
        .await?;
    for slot in 0..3 {
        viewer
            .open(vec![Role::View(slot), Role::ViewAudio(slot)])
            .await?;
    }
    viewer.open((3..19).map(Role::View).collect()).await?;
    viewer.client.connected().await?;
    println!(
        "SDP with 27 lines, {} negotiations: offer {} answer {} bytes, JSON message {} bytes",
        viewer.negotiations, viewer.largest[0], viewer.largest[1], viewer.largest[2]
    );
    let down = LinkProfile {
        kbps: args.down_kbps,
        queue_ms: args.queue_ms,
        delay_ms: args.delay_ms,
        jitter_ms: args.jitter_ms,
        reorder: args.reorder,
        loss_permille: args.loss_permille,
    };
    let up = LinkProfile {
        kbps: 0,
        queue_ms: 0,
        loss_permille: 0,
        ..down
    };
    viewer.client.set_link(up, down);
    versions(&mut viewer, args.changes).await?;
    sources(&mut viewer, args.changes).await?;
    {
        let log = viewer.client.log();
        println!(
            "negotiations at the end: {} ; key frames asked by the viewer {} ; dropped by the link {:?}",
            viewer.negotiations,
            log.asked.len(),
            log.dropped
        );
    }
    let stats = viewer.stats().await?;
    super::print_stats(&stats);
    Ok(())
}

/// Asks for `stream` on slot 0; returns when, in microseconds, it was asked,
/// acknowledged, and first shown.
async fn change(viewer: &mut Person, mark: u8, stream: Stream) -> anyhow::Result<Option<[u64; 3]>> {
    let asked = now_us();
    let from = viewer.client.log().arrivals.len();
    let view = ViewRequest {
        slot: 0,
        mark,
        stream,
    };
    viewer.watch(vec![view]).await?;
    let acknowledged = now_us();
    let track = if stream.light {
        Role::ShareLight.track()
    } else {
        Role::ShareFull.track()
    };
    for _ in 0..1000 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let log = viewer.client.log();
        let first = log.arrivals[from..].iter().find(|arrival| {
            arrival.shown
                && arrival.role == Role::View(0)
                && arrival.header.user == stream.user
                && arrival.header.track == track
        });
        if let Some(first) = first {
            return Ok(Some([asked, acknowledged, first.at_us]));
        }
    }
    Ok(None)
}

/// Uneven pause, so that changes fall anywhere in the stream.
async fn pause(index: u32) {
    let pause = 400 + u64::from(index) * 137 % 700;
    tokio::time::sleep(Duration::from_millis(pause)).await;
}

async fn versions(viewer: &mut Person, changes: u32) -> anyhow::Result<()> {
    change(viewer, 1, stream(1, false, false)).await?;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let from = viewer.client.log().arrivals.len();
    let (mut delays, mut failed) = (Vec::new(), 0);
    let mut order = Vec::new();
    for index in 0..changes {
        match change(viewer, 1, stream(1, false, index % 2 == 0)).await? {
            Some([asked, _, shown]) => delays.push((shown - asked) as f64 / 1000.0),
            None => failed += 1,
        }
        order.push(*delays.last().unwrap_or(&5000.0));
        pause(index).await;
    }
    let log = viewer.client.log();
    let slice = &log.arrivals[from..];
    let mut gaps = gaps(slice, Role::View(0));
    let (lost, sound_gap) = sound_holes(slice);
    println!(
        "VERSIONS {changes} changes, {failed} failed | first picture ms: {}",
        spread(&mut delays)
    );
    let halves = |odd: usize| -> Vec<f64> { delays_by_order(&order, odd) };
    println!(
        "  to light: {} | to full: {}",
        spread(&mut halves(0)),
        spread(&mut halves(1))
    );
    println!(
        "  between two shown pictures ms: {} | sound: {lost} lost, largest hole {sound_gap:.0} ms",
        spread(&mut gaps)
    );
    Ok(())
}

/// One change out of two.
fn delays_by_order(order: &[f64], odd: usize) -> Vec<f64> {
    order.iter().skip(odd).step_by(2).copied().collect()
}

/// Times between two shown pictures of a slot, in milliseconds.
fn gaps(arrivals: &[Arrival], role: Role) -> Vec<f64> {
    let times: Vec<u64> = arrivals
        .iter()
        .filter(|arrival| arrival.role == role && arrival.shown)
        .map(|arrival| arrival.at_us)
        .collect();
    times
        .windows(2)
        .map(|pair| (pair[1] - pair[0]) as f64 / 1000.0)
        .collect()
}

/// Sounds missing and largest hole of the sound of slot 0.
fn sound_holes(arrivals: &[Arrival]) -> (u64, f64) {
    let sounds: Vec<&Arrival> = arrivals
        .iter()
        .filter(|arrival| arrival.role == Role::ViewAudio(0))
        .collect();
    let lost = sounds
        .windows(2)
        .map(|pair| {
            let next = pair[1].header.sequence;
            next.saturating_sub(pair[0].header.sequence + 1)
        })
        .sum();
    let hole = sounds
        .windows(2)
        .map(|pair| (pair[1].at_us - pair[0].at_us) as f64 / 1000.0)
        .fold(0.0, f64::max);
    (lost, hole)
}

async fn sources(viewer: &mut Person, changes: u32) -> anyhow::Result<()> {
    let (mut delays, mut failed) = (Vec::new(), 0);
    let (mut late, mut late_sounds, mut latest) = (0u64, 0u64, 0u64);
    let (mut wrong, mut unmarked) = (0u64, 0u64);
    for index in 0..changes {
        let mark = (index % 200) as u8 + 2;
        let wanted = 1 + (index + 1) % 2;
        let from = viewer.client.log().arrivals.len();
        let times = change(viewer, mark, stream(wanted, false, false)).await?;
        pause(index).await;
        let Some([asked, acknowledged, shown]) = times else {
            failed += 1;
            continue;
        };
        delays.push((shown - asked) as f64 / 1000.0);
        let log = viewer.client.log();
        for arrival in &log.arrivals[from..] {
            let old = arrival.header.user != wanted;
            unmarked += u64::from(arrival.mark.is_none());
            wrong += u64::from(old && arrival.mark == Some(mark));
            // What a client that trusted the acknowledgement would show.
            if old && arrival.at_us > acknowledged {
                match arrival.role {
                    Role::ViewAudio(_) => late_sounds += 1,
                    _ => late += 1,
                }
                latest = latest.max(arrival.at_us - acknowledged);
            }
        }
    }
    println!(
        "SOURCES {changes} changes, {failed} failed | first picture ms: {}",
        spread(&mut delays)
    );
    println!(
        "  old source with the new mark: {wrong} ; without mark: {unmarked} ; old source after the ack, dropped by the mark: {late} pictures, {late_sounds} sounds, up to {:.0} ms late",
        latest as f64 / 1000.0
    );
    Ok(())
}
