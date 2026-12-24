//! Point (a): everybody sees every webcam, plus shares, plus key frames
//! asked all together.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{Person, SHARE_SOUND, Target, print_stats, spread, stream, video};
use crate::generator::Role;
use crate::signal::{Plane, ViewRequest};

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, default_value_t = 16)]
    pub webcams: u32,
    /// Viewers without a webcam.
    #[arg(long, default_value_t = 1)]
    pub watchers: u32,
    #[arg(long, default_value_t = 3)]
    pub shares: u32,
    #[arg(long, default_value_t = 30)]
    pub seconds: u64,
    /// Everybody asks for every key frame at once, this often; 0: never.
    #[arg(long, default_value_t = 5)]
    pub keyframes_every: u64,
}

pub async fn run(args: Args) -> anyhow::Result<()> {
    let mut people = Vec::new();
    for user in 1..=args.webcams + args.watchers {
        let mut person = Person::join(&args.target, user, Plane::Screen).await?;
        let mut roles = Vec::new();
        if user <= args.shares {
            roles.extend([Role::ShareFull, Role::ShareAudio]);
        }
        if user <= args.webcams {
            roles.push(Role::WebcamFull);
        }
        for slot in 0..args.shares as u8 {
            roles.extend([Role::View(slot), Role::ViewAudio(slot)]);
        }
        roles.extend((3..3 + args.webcams as u8).map(Role::View));
        person.open(roles).await?;
        person.client.connected().await?;
        if user <= args.shares {
            person
                .client
                .publish(Role::ShareFull, Some(video(Role::ShareFull)));
            person.client.publish(Role::ShareAudio, Some(SHARE_SOUND));
        }
        if user <= args.webcams {
            tokio::time::sleep(Duration::from_millis(2)).await;
            person
                .client
                .publish(Role::WebcamFull, Some(video(Role::WebcamFull)));
        }
        people.push(person);
    }
    for person in &mut people {
        let shares = (1..=args.shares).map(|user| (user as u8 - 1, stream(user, false, false)));
        let webcams = (1..=args.webcams).map(|user| (user as u8 + 2, stream(user, true, false)));
        let own = person.user;
        let views = shares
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
    tokio::time::sleep(Duration::from_secs(3)).await;
    people[0].stats().await?;
    let before = counters(&people);
    let start = Instant::now();
    let mut next = args.keyframes_every;
    while start.elapsed() < Duration::from_secs(args.seconds) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if args.keyframes_every > 0 && start.elapsed().as_secs() >= next {
            next += args.keyframes_every;
            for person in &people {
                person.client.ask_keyframes();
            }
        }
    }
    let stats = people[0].stats().await?;
    let after = counters(&people);
    let seconds = start.elapsed().as_secs_f64();
    tokio::time::sleep(Duration::from_secs(1)).await;
    report(&people, &before, &after, seconds);
    print_stats(&stats);
    for person in &people {
        person.client.close();
    }
    Ok(())
}

type Counters = HashMap<(u32, u8), u64>;

/// Pictures published so far, by sender and track.
fn counters(people: &[Person]) -> Counters {
    let mut counters = HashMap::new();
    for person in people {
        for (role, count) in &person.client.log().published {
            counters.insert((person.user, role.track()), *count);
        }
    }
    counters
}

fn report(people: &[Person], before: &Counters, after: &Counters, seconds: f64) {
    let (mut expected, mut arrived, mut shown) = (0u64, 0u64, 0u64);
    let (mut delays, mut asked, mut bytes, mut refused, mut keyframes) =
        (Vec::new(), 0, 0u64, 0, 0);
    let (mut sounds, mut sounds_expected) = (0u64, 0u64);
    let mut worst = 0u64;
    for person in people {
        for ((user, track), end) in after {
            let count = end - before[&(*user, *track)];
            if *user == person.user {
                continue;
            }
            match *track {
                3 => sounds_expected += count,
                _ => expected += count,
            }
        }
        let log = person.client.log();
        asked += log.asked.len();
        refused += log.refused;
        let mut own = 0u64;
        for arrival in &log.arrivals {
            let key = (arrival.header.user, arrival.header.track);
            if !(before[&key]..after[&key]).contains(&arrival.header.sequence) {
                continue;
            }
            if key.1 == 3 {
                sounds += 1;
                continue;
            }
            own += 1;
            shown += u64::from(arrival.shown);
            keyframes += u64::from(arrival.keyframe);
            bytes += u64::from(arrival.bytes);
            delays.push(arrival.at_us.saturating_sub(arrival.header.sent_us) as f64 / 1000.0);
        }
        arrived += own;
        worst = worst.max(own);
    }
    println!(
        "VIDEO pictures lost {} of {expected} ({:.3} %), not shown {} | sounds lost {} of {sounds_expected} | {:.0} Mbit/s received | key frames received {keyframes} | clients asked {asked}, refused {refused}",
        expected - arrived,
        (expected - arrived) as f64 * 100.0 / expected as f64,
        arrived - shown,
        sounds_expected.saturating_sub(sounds),
        bytes as f64 * 8.0 / 1e6 / seconds,
    );
    println!("  picture delay ms: {}", spread(&mut delays));
}
