//! What is asked of what plays, and on which of the two: the music or the
//! video (F514, F522 to F524).

use anyhow::{Context, bail};
use disvoice_protocol::{
    ChannelId, PlaybackAction, PlaybackEntryId, PlaybackMedia, PlaybackPosition, PlaybackRequest,
    PlaybackSpeed,
};

use super::told::Told;

/// What is asked about a channel, once its name is known.
pub(super) enum Order {
    Pause,
    Resume,
    Seek(PlaybackPosition),
    Skip,
    /// The entry of this number in its queue, from 1.
    Remove(usize),
    Speed(PlaybackSpeed),
    Stop,
    Clear,
}

/// The request of an order on this channel, read from what plays there; on
/// `asked`, if it is said.
pub(super) fn request(
    told: &Told,
    asked: Option<PlaybackMedia>,
    order: Order,
) -> anyhow::Result<PlaybackRequest> {
    let channel_id: ChannelId = told.channel();
    let playing = || chosen(told, asked)?.context("nothing plays in this channel");
    let on_current = |action: &dyn Fn(PlaybackPosition) -> PlaybackAction| {
        let current = told.current(playing()?);
        let current = current.context("nothing plays in this channel")?;
        let action = action(current.clock.position_ms);
        Ok(control(current.entry.entry_id, action))
    };
    match order {
        Order::Pause => on_current(&|position_ms| PlaybackAction::Pause { position_ms }),
        Order::Resume => on_current(&|position_ms| PlaybackAction::Resume { position_ms }),
        Order::Seek(position_ms) => on_current(&|_| PlaybackAction::Seek { position_ms }),
        Order::Skip => on_current(&|_| PlaybackAction::Skip),
        Order::Speed(speed) => {
            // Music has no other speed (F523): no need to say which one.
            let video = told.current(PlaybackMedia::Video);
            let video = video.context("no video plays in this channel")?;
            let action = PlaybackAction::SetSpeed { speed };
            Ok(control(video.entry.entry_id, action))
        }
        Order::Remove(number) => {
            let queue = chosen(told, asked)?.map_or(&[][..], |media| told.waiting(media));
            let entry = number.checked_sub(1).and_then(|at| queue.get(at));
            let entry = entry.with_context(|| format!("no entry {number} in the queue"))?;
            Ok(control(entry.entry_id, PlaybackAction::Remove))
        }
        Order::Stop => {
            let media = playing()?;
            Ok(PlaybackRequest::StopPlayback { channel_id, media })
        }
        Order::Clear => {
            let media = playing()?;
            Ok(PlaybackRequest::ClearPlaybackQueue { channel_id, media })
        }
    }
}

fn control(entry_id: PlaybackEntryId, action: PlaybackAction) -> PlaybackRequest {
    PlaybackRequest::ControlPlayback { entry_id, action }
}

/// The one that an order acts on, as in the application (F514): the one
/// `asked` for, if it plays, else the only one that does; `None`: nothing
/// does.
fn chosen(told: &Told, asked: Option<PlaybackMedia>) -> anyhow::Result<Option<PlaybackMedia>> {
    let plays = |media: &PlaybackMedia| told.current(*media).is_some();
    if asked.is_some() {
        return Ok(asked.filter(plays));
    }
    let mut playing = PlaybackMedia::ALL.into_iter().filter(plays);
    match (playing.next(), playing.next()) {
        (Some(_), Some(_)) => {
            bail!("a music and a video play in this channel: add --media music or --media video")
        }
        (only, _) => Ok(only),
    }
}

#[cfg(test)]
mod tests {
    use PlaybackMedia::{Music, Video};

    use super::super::told::fabricated::{plays, replaced};
    use super::*;

    /// A channel where these entries play, each followed by two others.
    fn channel(entries: &[(PlaybackMedia, u64)]) -> Told {
        let mut told = Told::nothing(ChannelId::new(3).unwrap());
        for (media, number) in entries {
            told.hear(plays(3, *media, Some(*number)));
            told.hear(replaced(*media, &[number + 1, number + 2]));
        }
        told
    }

    /// Every order that acts on either.
    fn orders() -> [Order; 7] {
        [
            Order::Pause,
            Order::Resume,
            Order::Seek(PlaybackPosition::new(1000).unwrap()),
            Order::Skip,
            Order::Remove(2),
            Order::Stop,
            Order::Clear,
        ]
    }

    /// The kind this request acts on, in a channel where music has the numbers
    /// from 10 on.
    fn target(request: &PlaybackRequest) -> PlaybackMedia {
        match request {
            PlaybackRequest::ControlPlayback { entry_id, action } => {
                let media = if entry_id.get() < 10 { Video } else { Music };
                let rank = match action {
                    PlaybackAction::Remove => 2,
                    _ => 0,
                };
                assert_eq!(entry_id.get() % 10 - 1, rank, "{request:?}");
                media
            }
            PlaybackRequest::StopPlayback { media, .. }
            | PlaybackRequest::ClearPlaybackQueue { media, .. } => *media,
            other => panic!("{other:?}"),
        }
    }

    /// F514: alone, the one that plays needs no name.
    #[test]
    fn the_only_one_that_plays_is_meant() {
        for (media, number) in [(Music, 11), (Video, 1)] {
            let told = channel(&[(media, number)]);
            for asked in [None, Some(media)] {
                for order in orders() {
                    let request = request(&told, asked, order).unwrap();
                    assert_eq!(target(&request), media);
                }
            }
        }
    }

    /// F514: while both play, nothing is asked without saying which one.
    #[test]
    fn both_playing_one_must_be_named() {
        let told = channel(&[(Music, 11), (Video, 1)]);
        for order in orders() {
            let refused = request(&told, None, order).unwrap_err().to_string();
            assert!(refused.contains("--media"), "{refused}");
        }
        for media in [Music, Video] {
            for order in orders() {
                let request = request(&told, Some(media), order).unwrap();
                assert_eq!(target(&request), media);
            }
        }
    }

    /// F514: nothing is asked of one that does not play.
    #[test]
    fn what_does_not_play_is_an_error() {
        let video = channel(&[(Video, 1)]);
        for (told, asked) in [(&channel(&[]), None), (&video, Some(Music))] {
            for order in orders() {
                assert!(request(told, asked, order).is_err());
            }
        }
        assert!(request(&video, None, Order::Remove(3)).is_err());
        assert!(request(&video, None, Order::Remove(0)).is_err());
    }

    /// F523: the speed is that of the video, whatever else plays.
    #[test]
    fn the_speed_is_for_the_video() {
        let speed = PlaybackSpeed::Double;
        let both = channel(&[(Music, 11), (Video, 1)]);
        let asked = request(&both, None, Order::Speed(speed)).unwrap();
        assert_eq!(target(&asked), Video);
        let music = channel(&[(Music, 11)]);
        assert!(request(&music, None, Order::Speed(speed)).is_err());
    }
}
