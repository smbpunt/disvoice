//! Suivi de T62 : coût des réactions dans une page d'historique. Le
//! serveur lit les réactions par une requête SQLite par message de la
//! page. Mesure : page des 50 derniers messages d'un canal dont chaque
//! message porte 3 emojis, contre la même page d'un canal sans réaction,
//! demandées à tour de rôle par les membres.

use anyhow::{Result, bail};
use disvoice_protocol::ChannelId;

use crate::clients::{self, Pool};
use crate::measure::{ms, percentile, summary};

/// Emojis posés sur chaque message (forme exacte de la table).
const EMOJIS: [&str; 3] = ["👍", "🎉", "😀"];
/// Pages demandées par canal et par passe.
const REQUESTS: usize = 200;

/// `with` reçoit les réactions, `without` n'en a aucune ; tous deux en
/// historique complet et lisibles par les membres.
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
        bail!("page de {} messages au lieu de 50", page.ids.len());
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
