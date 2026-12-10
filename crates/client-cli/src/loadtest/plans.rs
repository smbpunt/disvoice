//! Distribution of the load test clients across channels, their audio role
//! (speaker or listener) and, with `--screen`, their role in the screen
//! shares.

use anyhow::bail;

use super::LoadtestArgs;
use super::client::{ClientPlan, Part};
use super::setup::TestChannel;
use super::sharing::ScreenPart;

/// Distribution requested by the arguments.
pub(super) fn of(args: &LoadtestArgs, channels: &[TestChannel]) -> anyhow::Result<Vec<ClientPlan>> {
    if args.screen {
        with_screen(args, channels)
    } else {
        Ok(even(args, channels))
    }
}

/// Distribution of the clients: in turn into each channel; the first to
/// arrive in each channel speak.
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

/// Distribution with `--screen`: the first channels each get a sharer and
/// its viewers, the other clients are spread in turn over the remaining
/// channels; the first to arrive in each channel speak.
fn with_screen(args: &LoadtestArgs, channels: &[TestChannel]) -> anyhow::Result<Vec<ClientPlan>> {
    let group = 1 + args.viewers_per_share;
    let watching = args.shares * group;
    if args.shares == 0 || args.shares > channels.len() || watching > args.clients {
        bail!(
            "{} shares of {} viewers need {watching} clients and {} channels",
            args.shares,
            args.viewers_per_share,
            args.shares
        );
    }
    let others = &channels[args.shares..];
    if others.is_empty() && args.clients > watching {
        bail!("no channel for the clients outside the shares");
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
