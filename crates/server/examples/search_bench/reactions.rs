//! T62 follow-up: cost of reactions in a history page. The
//! server reads the reactions through one SQLite query per message of the
//! page. Measure: page of the 50 latest messages of a channel where each
//! message carries 3 emojis, against the same page of a channel without reactions,
//! requested in turn by the members.

use anyhow::{Result, bail};
use disvoice_protocol::ChannelId;

use crate::clients::{self, Pool};
use crate::measure::{ms, percentile, summary};

/// Emojis placed on each message (exact shape of the table).
const EMOJIS: [&str; 3] = ["👍", "🎉", "😀"];
/// Pages requested per channel and per pass.
const REQUESTS: usize = 200;

/// `with` receives the reactions, `without` has none; both with
/// full history and readable by the members.
pub(crate) async fn page_cost(
    authors: &mut Pool,
    members: &mut Pool,
    with: ChannelId,
    without: ChannelId,
    passes: usize,
) -> Result<()> {
    println!("== Réactions dans une page d'historique (suivi de T62)");
    let (_, page) = clients::latest(authors.take().await, with).await?;
    if page.ids.len() != 50 {
        bail!("page of {} messages instead of 50", page.ids.len());
    }
    for id in &page.ids {
        for emoji in EMOJIS {
            clients::react(authors.take().await, *id, emoji).await?;
        }
    }
    let (mut reacted, mut bare) = (Vec::new(), Vec::new());
    for _ in 0..passes {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for _ in 0..REQUESTS {
            a.push(ms(clients::latest(members.take().await, with).await?.0));
            b.push(ms(clients::latest(members.take().await, without).await?.0));
        }
        let (a, b) = (percentile(&a, 0.5), percentile(&b, 0.5));
        println!("médianes : avec réactions {a:.3} ms, sans réaction {b:.3} ms");
        reacted.push(a);
        bare.push(b);
    }
    let gaps: Vec<f64> = reacted.iter().zip(&bare).map(|(a, b)| a - b).collect();
    println!(
        "page de 50 avec 150 réactions, aller-retour (ms) : {}",
        summary(&reacted, true)
    );
    println!("même page sans réaction (ms) : {}", summary(&bare, true));
    println!("écart (ms) : {}", summary(&gaps, true));
    Ok(())
}
