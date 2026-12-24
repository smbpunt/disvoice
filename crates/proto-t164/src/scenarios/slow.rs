//! Point (d): one viewer behind a slow link among others.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{Person, SHARE_SOUND, Target, print_stats, stream, video};
use crate::generator::Role;
use crate::picture::now_us;
use crate::shaper::LinkProfile;
use crate::signal::{Plane, ViewRequest};

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, default_value_t = 8)]
    pub webcams: u32,
    /// Viewers with a good link, senders included.
    #[arg(long, default_value_t = 15)]
    pub viewers: u32,
    /// Downstream link of the slow viewer, phase by phase, in kbit/s; 0:
    /// unlimited.
    #[arg(long, value_delimiter = ',', default_value = "50000,5000,50000")]
    pub phases: Vec<u32>,
    #[arg(long, default_value_t = 30)]
    pub phase_seconds: u64,
    #[arg(long, default_value_t = 200)]
    pub queue_ms: u32,
    /// Link of the other viewers, in kbit/s; 0: unlimited.
    #[arg(long, default_value_t = 0)]
    pub others_kbps: u32,
}

pub async fn run(args: Args) -> anyhow::Result<()> {
    let slow = args.viewers + 1;
    let link = |kbps: u32| LinkProfile {
        queue_ms: args.queue_ms,
        ..LinkProfile::bottleneck(kbps)
    };
    let mut people = Vec::new();
    for user in 1..=slow {
        let mut person = Person::join(&args.target, user, Plane::Screen).await?;
        let kbps = if user == slow {
            args.phases[0]
        } else {
            args.others_kbps
        };
        if kbps > 0 || user == slow {
            person.client.set_link(
                LinkProfile {
                    delay_ms: 10,
                    ..LinkProfile::default()
                },
                link(kbps),
            );
        }
        let mut roles = Vec::new();
        if user == 1 {
            roles.extend([Role::ShareFull, Role::ShareLight, Role::ShareAudio]);
        }
        if user <= args.webcams {
            roles.extend([Role::WebcamFull, Role::WebcamLight]);
        }
        roles.extend([Role::View(0), Role::ViewAudio(0)]);
        roles.extend((3..3 + args.webcams as u8).map(Role::View));
        person.open(roles.clone()).await?;
        person.client.connected().await?;
        for role in roles {
            match role {
                Role::ShareFull | Role::ShareLight | Role::WebcamFull | Role::WebcamLight => {
                    person.client.publish(role, Some(video(role)));
                }
                Role::ShareAudio => person.client.publish(role, Some(SHARE_SOUND)),
                _ => {}
            }
        }
        people.push(person);
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    people[0].stats().await?;
    let start = now_us();
    for person in &mut people {
        let own = person.user;
        let share = (0u8, stream(1, false, false));
        let webcams = (1..=args.webcams).map(|user| (user as u8 + 2, stream(user, true, false)));
        let views = std::iter::once(share)
            .chain(webcams)
            .filter(|(_, stream)| stream.user != own)
            .map(|(slot, stream)| ViewRequest {
                slot,
                mark: 1,
                stream,
            })
            .collect();
        person.watch(views).await?;
    }
    for (index, kbps) in args.phases.iter().enumerate() {
        if index > 0 {
            let up = LinkProfile {
                delay_ms: 10,
                ..LinkProfile::default()
            };
            people[slow as usize - 1].client.set_link(up, link(*kbps));
        }
        tokio::time::sleep(Duration::from_secs(args.phase_seconds)).await;
    }
    let stats = people[0].stats().await?;
    let total = args.phases.len() as u64 * args.phase_seconds;
    let second = |time: u64| time.saturating_sub(start) as f64 / 1e6;
    let line = |user: u32| {
        let mut series = BTreeMap::new();
        for (time, _, kbps) in stats.estimates.iter().filter(|entry| entry.1 == user) {
            series.insert(second(*time) as u64, *kbps);
        }
        let mut last = 0;
        let values: Vec<String> = (0..total)
            .map(|at| {
                last = series.get(&at).copied().unwrap_or(last);
                format!("{:.1}", f64::from(last) / 1000.0)
            })
            .collect();
        values.join(" ")
    };
    println!(
        "SLOW phases {:?} kbit/s of {} s",
        args.phases, args.phase_seconds
    );
    println!(
        "  slow viewer, estimate each second, Mbit/s: {}",
        line(slow)
    );
    println!("  viewer 9, same: {}", line(args.webcams + 1));
    let served = |user: u32| -> String {
        let steps = stats.served.iter().filter(|entry| entry.1 == user);
        let texts: Vec<String> = steps
            .map(|(time, _, [full, light, cut])| {
                format!("{:.1}s {full}/{light}/{cut}", second(*time))
            })
            .collect();
        texts.join(", ")
    };
    println!("  slow viewer, served full/light/cut: {}", served(slow));
    println!("  viewer 9, same: {}", served(args.webcams + 1));
    for phase in 0..args.phases.len() as u64 {
        let window = start + phase * args.phase_seconds * 1_000_000
            ..start + (phase + 1) * args.phase_seconds * 1_000_000;
        phase_report(&args, &people, phase, window);
    }
    print_stats(&stats);
    Ok(())
}

fn phase_report(args: &Args, people: &[Person], phase: u64, window: std::ops::Range<u64>) {
    let slow = &people[people.len() - 1];
    let seconds = args.phase_seconds as f64;
    // Key frames of the full versions, as seen by a viewer with a good link.
    let witness = people[args.webcams as usize].client.log();
    let keyframes = witness
        .arrivals
        .iter()
        .filter(|arrival| window.contains(&arrival.at_us) && arrival.keyframe)
        .count();
    let streams = args.webcams as f64 + 1.0;
    drop(witness);
    let mut lost = 0u64;
    let mut asked = 0;
    for person in &people[..people.len() - 1] {
        let log = person.client.log();
        asked += log
            .asked
            .iter()
            .filter(|(time, _)| window.contains(time))
            .count();
        let mut last = BTreeMap::new();
        for arrival in &log.arrivals {
            let key = (arrival.header.user, arrival.header.track);
            let previous = last.insert(key, arrival.header.sequence);
            if let Some(previous) = previous
                && window.contains(&arrival.at_us)
                && matches!(arrival.role, Role::View(_))
            {
                lost += arrival.header.sequence.saturating_sub(previous + 1);
            }
        }
    }
    let log = slow.client.log();
    let shown: Vec<_> = log
        .arrivals
        .iter()
        .filter(|arrival| window.contains(&arrival.at_us) && matches!(arrival.role, Role::View(_)))
        .collect();
    let bytes: u64 = shown.iter().map(|arrival| u64::from(arrival.bytes)).sum();
    let mut delays: Vec<f64> = shown
        .iter()
        .map(|arrival| (arrival.at_us - arrival.header.sent_us) as f64 / 1000.0)
        .collect();
    let sounds: Vec<_> = log
        .arrivals
        .iter()
        .filter(|arrival| {
            window.contains(&arrival.at_us) && matches!(arrival.role, Role::ViewAudio(_))
        })
        .collect();
    let sound_lost: u64 = sounds
        .windows(2)
        .map(|pair| {
            let next = pair[1].header.sequence;
            next.saturating_sub(pair[0].header.sequence + 1)
        })
        .sum();
    println!(
        "  phase {phase} ({} kbit/s): others: {:.2} key frames/s per stream, {lost} pictures lost, asked {asked} | slow: {:.1} Mbit/s, {:.0} pictures/s, not shown {}, asked {}, sound lost {sound_lost}/{} , picture delay ms {}",
        args.phases[phase as usize],
        keyframes as f64 / seconds / streams,
        bytes as f64 * 8.0 / 1e6 / seconds,
        shown.len() as f64 / seconds,
        shown.iter().filter(|arrival| !arrival.shown).count(),
        log.asked
            .iter()
            .filter(|(time, _)| window.contains(time))
            .count(),
        sounds.len(),
        super::spread(&mut delays),
    );
}
