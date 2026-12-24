//! 50 voice clients, in their own process: loss and relay delay.

use std::time::Duration;

use super::{Person, Target, spread};
use crate::generator::{Media, Role};
use crate::signal::Plane;

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, default_value_t = 50)]
    pub clients: u32,
    #[arg(long, default_value_t = 3)]
    pub channels: u32,
    #[arg(long, default_value_t = 5)]
    pub speakers: u32,
    #[arg(long, default_value_t = 30)]
    pub seconds: u64,
}

const FIRST_USER: u32 = 1000;

pub async fn run(args: Args) -> anyhow::Result<()> {
    let mut people = Vec::new();
    for index in 0..args.clients {
        let user = FIRST_USER + index;
        let mut person = Person::join(&args.target, user, Plane::Voice).await?;
        let speaks = index / args.channels < args.speakers;
        let mates = (0..args.clients)
            .filter(|other| other % args.channels == index % args.channels && *other != index);
        let mut roles = vec![Role::Mic];
        roles.extend(mates.map(|other| Role::Hear(FIRST_USER + other)));
        person.open(roles).await?;
        person.client.connected().await?;
        people.push((person, speaks));
    }
    for (index, (person, speaks)) in people.iter().enumerate() {
        if *speaks {
            tokio::time::sleep(Duration::from_millis(index as u64 % 7)).await;
            person.client.publish(Role::Mic, Some(Media::Sound(160)));
        }
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let sent = |people: &[(Person, bool)]| -> Vec<u64> {
        people
            .iter()
            .map(|(person, _)| {
                let log = person.client.log();
                log.published.get(&Role::Mic).copied().unwrap_or(0)
            })
            .collect()
    };
    let start = sent(&people);
    tokio::time::sleep(Duration::from_secs(args.seconds)).await;
    let end = sent(&people);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (mut expected, mut received, mut refused) = (0u64, 0u64, 0u64);
    let mut delays = Vec::new();
    for (index, (person, _)) in people.iter().enumerate() {
        for other in 0..people.len() {
            if other != index && other as u32 % args.channels == index as u32 % args.channels {
                expected += end[other] - start[other];
            }
        }
        let log = person.client.log();
        refused += log.refused;
        for arrival in &log.arrivals {
            let other = (arrival.header.user - FIRST_USER) as usize;
            if (start[other]..end[other]).contains(&arrival.header.sequence) {
                received += 1;
                delays.push(arrival.at_us.saturating_sub(arrival.header.sent_us) as f64 / 1000.0);
            }
        }
    }
    println!(
        "VOICE lost {} of {expected} (refused by the client sockets: {refused}) | delay ms: {}",
        expected - received,
        spread(&mut delays)
    );
    Ok(())
}
