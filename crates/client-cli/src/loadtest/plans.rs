//! Distribution of the load test clients across channels, their audio role
//! (speaker or listener) and their role in the synthetic videos.

use anyhow::bail;

use super::LoadtestArgs;
use super::client::{ClientPlan, Part};
use super::music::MusicPart;
use super::setup::TestChannel;
use super::sharing::ScreenPart;

/// Client who takes part in the videos: the rank of its channel, its role.
type Seat = (usize, ScreenPart);

/// Distribution requested by the arguments.
pub(super) fn of(args: &LoadtestArgs, channels: &[TestChannel]) -> anyhow::Result<Vec<ClientPlan>> {
    let (seats, busy) = match args.video.webcams {
        Some(webcams) => (together(args, webcams), 1),
        None if args.video.screen => (apart(args), args.video.shares()),
        None => (Vec::new(), 0),
    };
    if args.video.screen && args.video.shares() == 0 {
        bail!("--screen needs at least one share");
    }
    if busy > channels.len() || seats.len() > args.clients {
        bail!(
            "these videos need {} clients and {busy} channels",
            seats.len()
        );
    }
    if busy == channels.len() && args.clients > seats.len() {
        bail!("no channel for the clients outside the videos");
    }
    Ok(place(args, channels, &seats, busy))
}

/// `--screen`: the first channels each get a sharer and its viewers.
fn apart(args: &LoadtestArgs) -> Vec<Seat> {
    let sharer = ScreenPart {
        shares: true,
        ..ScreenPart::default()
    };
    let viewer = ScreenPart {
        seen_shares: 1,
        ..ScreenPart::default()
    };
    (0..args.video.shares())
        .flat_map(|slot| {
            let viewers = std::iter::repeat_n(viewer, args.video.viewers_per_share);
            std::iter::once(sharer)
                .chain(viewers)
                .map(move |part| (slot, part))
        })
        .collect()
}

/// `--webcams`: everyone in the first channel, those who film first, some of
/// whom share too, the slow connections last; each receives all the videos of
/// the others.
fn together(args: &LoadtestArgs, webcams: usize) -> Vec<Seat> {
    let shares = args.video.shares();
    let people = webcams + args.video.watchers;
    let part = |index| {
        let (films, shares_too) = (index < webcams, index < shares);
        ScreenPart {
            shares: shares_too,
            films,
            slow: index >= people - args.video.slow_watchers,
            seen_shares: shares - usize::from(shares_too),
            seen_webcams: webcams - usize::from(films),
        }
    };
    (0..people).map(|index| (0, part(index))).collect()
}

/// The first clients take these seats, in the `busy` first channels; the
/// others are spread in turn over the remaining channels. The first to arrive
/// in each channel speak.
fn place(
    args: &LoadtestArgs,
    channels: &[TestChannel],
    seats: &[Seat],
    busy: usize,
) -> Vec<ClientPlan> {
    let mut members = vec![0usize; channels.len()];
    let clients = (0..args.clients).map(|index| {
        let (slot, screen) = match seats.get(index) {
            Some(seat) => *seat,
            None => {
                let slot = busy + (index - seats.len()) % (channels.len() - busy);
                (slot, ScreenPart::default())
            }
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
            music: MusicPart::of(slot, position),
        }
    });
    clients.collect()
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use disvoice_protocol::{Bitrate, ChannelId};

    use super::*;

    #[derive(Debug, Parser)]
    struct Line {
        #[command(flatten)]
        args: LoadtestArgs,
    }

    /// Each one watches all the videos of the channel but its own.
    #[test]
    fn everyone_watches_the_videos_of_the_others() {
        let words = "loadtest host:1 --clients 6 --channels 2 --webcams 3 --shares 1 \
                     --watchers 2 --slow-watchers 1";
        let args = Line::parse_from(words.split_whitespace()).args;
        let channel = |id| TestChannel {
            id: ChannelId::new(id).unwrap(),
            bitrate: Bitrate::DEFAULT,
        };
        let plans = of(&args, &[channel(1), channel(2)]).unwrap();
        let seen = plans.iter().map(|plan| {
            let screen = plan.screen;
            (screen.seen_shares, screen.seen_webcams, screen.slow)
        });
        let expected = [
            (0, 2, false),
            (1, 2, false),
            (1, 2, false),
            (1, 3, false),
            (1, 3, true),
            (0, 0, false),
        ];
        assert_eq!(seen.collect::<Vec<_>>(), expected);
        let first = plans.iter().filter(|plan| plan.channel == channel(1).id);
        assert_eq!(first.count(), 5);
    }
}
