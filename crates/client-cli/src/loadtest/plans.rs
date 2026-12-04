//! Répartition des clients du test de charge entre les canaux, leur rôle
//! audio (locuteur ou auditeur) et, avec `--screen`, leur rôle dans les
//! partages d'écran.

use anyhow::bail;

use super::LoadtestArgs;
use super::client::{ClientPlan, Part};
use super::setup::TestChannel;
use super::sharing::ScreenPart;

/// Répartition demandée par les arguments.
pub(super) fn of(args: &LoadtestArgs, channels: &[TestChannel]) -> anyhow::Result<Vec<ClientPlan>> {
    if args.screen {
        with_screen(args, channels)
    } else {
        Ok(even(args, channels))
    }
}

/// Répartition des clients : tour à tour dans chaque canal ; les premiers
/// arrivés de chaque canal parlent.
fn even(args: &LoadtestArgs, channels: &[TestChannel]) -> Vec<ClientPlan> {
    (0..args.clients)
        .map(|index| {
            let channel = &channels[index % channels.len()];
            ClientPlan {
                index,
                channel: channel.id,
                bitrate: channel.bitrate,
                part: if index / channels.len() < args.speakers_per_channel {
                    Part::Speaker
                } else {
                    Part::Listener
                },
                screen: ScreenPart::None,
            }
        })
        .collect()
}

/// Répartition avec `--screen` : les premiers canaux reçoivent chacun un
/// partageur et ses spectateurs, les autres clients se répartissent tour à
/// tour dans les canaux restants ; les premiers arrivés de chaque canal
/// parlent.
fn with_screen(args: &LoadtestArgs, channels: &[TestChannel]) -> anyhow::Result<Vec<ClientPlan>> {
    let group = 1 + args.viewers_per_share;
    let watching = args.shares * group;
    if args.shares == 0 || args.shares > channels.len() || watching > args.clients {
        bail!(
            "{} partages de {} spectateurs demandent {watching} clients et {} canaux",
            args.shares,
            args.viewers_per_share,
            args.shares
        );
    }
    let others = &channels[args.shares..];
    if others.is_empty() && args.clients > watching {
        bail!("aucun canal pour les clients hors des partages");
    }
    let mut members = vec![0usize; channels.len()];
    let plans = (0..args.clients)
        .map(|index| {
            let (slot, screen) = if index < watching {
                let part = if index % group == 0 {
                    ScreenPart::Sharer
                } else {
                    ScreenPart::Viewer
                };
                (index / group, part)
            } else {
                let slot = args.shares + (index - watching) % others.len();
                (slot, ScreenPart::None)
            };
            let channel = &channels[slot];
            let position = members[slot];
            members[slot] += 1;
            ClientPlan {
                index,
                channel: channel.id,
                bitrate: channel.bitrate,
                part: if position < args.speakers_per_channel {
                    Part::Speaker
                } else {
                    Part::Listener
                },
                screen,
            }
        })
        .collect();
    Ok(plans)
}
