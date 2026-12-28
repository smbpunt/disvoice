//! What a voice channel plays and what waits there, as the server tells it:
//! the music on one side, the videos on the other.

use disvoice_protocol::{
    ChannelId, CurrentPlayback, PLAYBACK_PAGE_SIZE, PlaybackEntry, PlaybackEvent, PlaybackMedia,
    PlaybackQueue, PlaybackQueueChange,
};

/// What is known of one kind; `None`: not told yet.
#[derive(Debug, Default)]
struct Kind {
    current: Option<Option<CurrentPlayback>>,
    queue: Option<PlaybackQueue>,
}

/// What is known of a channel.
#[derive(Debug)]
pub(super) struct Told {
    channel: ChannelId,
    music: Kind,
    video: Kind,
    /// The last page of a queue was full: another one may follow at once.
    goes_on: bool,
}

impl Told {
    /// Nothing yet.
    pub(super) fn nothing(channel: ChannelId) -> Self {
        Self {
            channel,
            music: Kind::default(),
            video: Kind::default(),
            goes_on: false,
        }
    }

    fn kind(&mut self, media: PlaybackMedia) -> &mut Kind {
        match media {
            PlaybackMedia::Music => &mut self.music,
            PlaybackMedia::Video => &mut self.video,
        }
    }

    /// Takes what this event says of the channel.
    pub(super) fn hear(&mut self, event: PlaybackEvent) {
        match event {
            PlaybackEvent::PlaybackChanged {
                channel_id,
                media,
                current,
            } if channel_id == self.channel => self.kind(media).current = Some(current),
            PlaybackEvent::PlaybackQueueChanged {
                channel_id,
                media,
                change,
            } if channel_id == self.channel => {
                self.goes_on = full(&change);
                self.kind(media).change(change);
            }
            PlaybackEvent::PlaybackChanged { .. }
            | PlaybackEvent::PlaybackQueueChanged { .. }
            | PlaybackEvent::PlaybackStopped { .. }
            | PlaybackEvent::PlaybackQueued { .. }
            | PlaybackEvent::PlaybackFailed { .. }
            | PlaybackEvent::PlaybackSearchResults { .. }
            | PlaybackEvent::PlaybackStatus { .. } => {}
        }
    }

    /// Was everything told, of both kinds?
    pub(super) fn whole(&self) -> bool {
        let told = |kind: &Kind| kind.current.is_some() && kind.queue.is_some();
        told(&self.music) && told(&self.video)
    }

    /// May more of a queue be on its way? Its pages leave together, 50 entries
    /// each but the last.
    pub(super) fn goes_on(&self) -> bool {
        self.goes_on
    }

    /// What plays: the music, then the video.
    pub(super) fn current(&self) -> impl Iterator<Item = &CurrentPlayback> {
        let kinds = [&self.music, &self.video].into_iter();
        kinds.filter_map(|kind| kind.current.as_ref()?.as_ref())
    }

    /// What waits, music and videos together, numbered as in the application:
    /// the first launched first, each queue in its own order.
    pub(super) fn waiting(&self) -> impl Iterator<Item = &PlaybackEntry> {
        let (mut music, mut video) = (self.music.waiting(), self.video.waiting());
        std::iter::from_fn(move || {
            let first = match (music.first(), video.first()) {
                (Some(one), Some(other)) if other.entry_id < one.entry_id => &mut video,
                (Some(_), _) => &mut music,
                (None, _) => &mut video,
            };
            first.split_off_first()
        })
    }
}

fn full(change: &PlaybackQueueChange) -> bool {
    match change {
        PlaybackQueueChange::Replaced { entries } | PlaybackQueueChange::Added { entries } => {
            entries.as_slice().len() == PLAYBACK_PAGE_SIZE
        }
        PlaybackQueueChange::Removed { .. } | PlaybackQueueChange::Moved { .. } => false,
    }
}

impl Kind {
    fn waiting(&self) -> &[PlaybackEntry] {
        self.queue.as_ref().map_or(&[], |queue| queue.as_slice())
    }

    /// A queue never told is unknown: a difference with it says nothing.
    fn change(&mut self, change: PlaybackQueueChange) {
        let known = match change {
            PlaybackQueueChange::Replaced { .. } => Some(PlaybackQueue::default()),
            PlaybackQueueChange::Added { .. }
            | PlaybackQueueChange::Removed { .. }
            | PlaybackQueueChange::Moved { .. } => self.queue.take(),
        };
        self.queue = known.map(|known| known.changed(change));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{
        Nickname, PlaybackClock, PlaybackEntryId, PlaybackPage, PlaybackPosition,
        PlaybackRequester, PlaybackSpeed, PlaybackState, PreviewTitle, UserId, VideoId,
    };

    const MUSIC: PlaybackMedia = PlaybackMedia::Music;
    const VIDEO: PlaybackMedia = PlaybackMedia::Video;

    fn entry(number: u64) -> PlaybackEntry {
        PlaybackEntry {
            entry_id: PlaybackEntryId::new(number).unwrap(),
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("Un titre").unwrap(),
            requester: PlaybackRequester {
                user_id: UserId::new(1).unwrap(),
                nickname: Nickname::new("clio").unwrap(),
            },
            duration_ms: None,
        }
    }

    fn plays(channel: u64, media: PlaybackMedia, number: Option<u64>) -> PlaybackEvent {
        let clock = PlaybackClock {
            state: PlaybackState::Playing,
            position_ms: PlaybackPosition::new(0).unwrap(),
            speed: PlaybackSpeed::Normal,
        };
        PlaybackEvent::PlaybackChanged {
            channel_id: ChannelId::new(channel).unwrap(),
            media,
            current: number.map(|number| CurrentPlayback {
                entry: entry(number),
                clock,
                note: None,
                hold: None,
            }),
        }
    }

    fn queue(media: PlaybackMedia, change: PlaybackQueueChange) -> PlaybackEvent {
        PlaybackEvent::PlaybackQueueChanged {
            channel_id: ChannelId::new(3).unwrap(),
            media,
            change,
        }
    }

    fn page(numbers: &[u64]) -> PlaybackPage {
        PlaybackPage::new(numbers.iter().map(|one| entry(*one)).collect()).unwrap()
    }

    fn replaced(media: PlaybackMedia, numbers: &[u64]) -> PlaybackEvent {
        let entries = page(numbers);
        queue(media, PlaybackQueueChange::Replaced { entries })
    }

    fn numbers(told: &Told) -> (Vec<u64>, Vec<u64>) {
        let current = told.current().map(|one| one.entry.entry_id.get());
        let waiting = told.waiting().map(|one| one.entry_id.get());
        (current.collect(), waiting.collect())
    }

    /// F519: the end of one kind leaves the other as it was.
    #[test]
    fn a_null_of_one_kind_does_not_erase_the_other() {
        let mut told = Told::nothing(ChannelId::new(3).unwrap());
        told.hear(plays(3, VIDEO, Some(7)));
        told.hear(plays(3, MUSIC, None));
        told.hear(replaced(VIDEO, &[8, 9]));
        assert!(!told.whole(), "the queue of music is not told yet");
        told.hear(replaced(MUSIC, &[]));
        assert!(told.whole());
        assert_eq!(numbers(&told), (vec![7], vec![8, 9]));
        told.hear(plays(3, MUSIC, Some(10)));
        told.hear(replaced(MUSIC, &[11]));
        told.hear(plays(3, VIDEO, None));
        told.hear(replaced(VIDEO, &[]));
        assert_eq!(numbers(&told), (vec![10], vec![11]));
        told.hear(plays(4, MUSIC, None));
        assert_eq!(numbers(&told).0, [10], "another channel");
    }

    /// F519: an entry has the number that the application shows.
    #[test]
    fn both_queues_are_numbered_together() {
        let mut told = Told::nothing(ChannelId::new(3).unwrap());
        told.hear(replaced(MUSIC, &[2, 5]));
        told.hear(replaced(VIDEO, &[4, 3, 6]));
        assert_eq!(numbers(&told).1, [2, 4, 3, 5, 6]);
    }

    /// F519: a long queue comes in several messages.
    #[test]
    fn a_queue_goes_on_with_what_is_added() {
        let mut told = Told::nothing(ChannelId::new(3).unwrap());
        let added = |numbers| PlaybackQueueChange::Added {
            entries: page(numbers),
        };
        told.hear(queue(VIDEO, added(&[1])));
        assert_eq!(numbers(&told).1, [0; 0], "never told whole");
        told.hear(replaced(VIDEO, &[1, 2]));
        told.hear(queue(VIDEO, added(&[3])));
        assert_eq!(numbers(&told).1, [1, 2, 3]);
        assert!(!told.goes_on());
        let first: Vec<u64> = (1..=50).collect();
        told.hear(replaced(VIDEO, &first));
        assert!(told.goes_on(), "a full page");
        told.hear(queue(VIDEO, added(&[51])));
        assert!(!told.goes_on());
        assert_eq!(numbers(&told).1.len(), 51);
    }
}
