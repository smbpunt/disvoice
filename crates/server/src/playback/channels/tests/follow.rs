//! The queues as the members follow them, by the messages alone: the same on
//! both sides, whatever happens to them (F519, F562).

use disvoice_protocol::{
    MAX_FRAME_BYTES, MAX_NICKNAME_CHARS, MAX_PLAYBACK_MS, MAX_PREVIEW_TITLE_CHARS, PlaybackQueue,
    PlaybackQueueChange,
};

use super::*;
use crate::playback::channels::change_messages;

/// Never seated, asks for the queues of channel 1 as an admin.
const ADMIN: u64 = 9;

/// Numbers that look random, the same at each run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }

    fn pick<T: Copy>(&mut self, among: &[T]) -> Option<T> {
        (!among.is_empty()).then(|| among[self.below(among.len())])
    }
}

/// The queues of channel 1 as a client knows them: never told, one is unknown,
/// and a difference with it says nothing.
#[derive(Debug, Default)]
struct Reader(BTreeMap<PlaybackMedia, PlaybackQueue>);

impl Reader {
    fn hear(&mut self, message: &ServerMessage) {
        let text = serde_json::to_string(message).unwrap();
        assert!(text.len() <= MAX_FRAME_BYTES, "{} bytes", text.len());
        let ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
            channel_id,
            media,
            change,
        }) = serde_json::from_str(&text).unwrap()
        else {
            return;
        };
        if channel_id != channel(1) {
            return;
        }
        if let Some(known) = PlaybackQueue::followed(self.0.remove(&media), change) {
            self.0.insert(media, known);
        }
    }
}

fn deck(media: PlaybackMedia) -> Deck {
    Deck {
        media,
        ..videos_of(1)
    }
}

/// Channel 1, and those who follow it: whoever sits there, and an admin.
struct Rig {
    playbacks: Playbacks,
    dice: Dice,
    now: u64,
    readers: BTreeMap<u64, Reader>,
    /// Differences told so far, by kind.
    told: BTreeMap<&'static str, usize>,
}

impl Rig {
    /// Hands over what there is to tell, as the task does: what changed, then
    /// the whole for whoever asked.
    fn deliver(&mut self) {
        let untold = self.playbacks.take_untold();
        let present = self.playbacks.present(channel(1));
        for (deck, changes) in untold.queues {
            for message in change_messages(deck, changes.told()) {
                self.count(&message);
                for (id, reader) in &mut self.readers {
                    if *id == ADMIN || present.contains(&user(*id)) {
                        reader.hear(&message);
                    }
                }
            }
        }
        for (who, place) in untold.asked {
            let whole = self.playbacks.whole(place, s(self.now));
            let reader = self.readers.entry(who.get()).or_default();
            whole.iter().for_each(|message| reader.hear(message));
        }
    }

    fn count(&mut self, message: &ServerMessage) {
        let ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged { change, .. }) = message
        else {
            panic!("{message:?}")
        };
        let kind = match change {
            PlaybackQueueChange::Replaced { entries } => {
                // The entries of a queue are sent again to nobody.
                assert!(entries.as_slice().is_empty());
                "emptied"
            }
            PlaybackQueueChange::Added { .. } => "added",
            PlaybackQueueChange::Removed { .. } => "removed",
            PlaybackQueueChange::Moved { .. } => "moved",
            PlaybackQueueChange::Unknown => "unknown",
        };
        *self.told.entry(kind).or_default() += 1;
    }

    /// Entries of both queues of the channel, those that play included.
    fn numbers(&self) -> Vec<u64> {
        entries(&self.playbacks)
            .into_iter()
            .map(|(_, entry)| entry)
            .collect()
    }

    fn ask(&mut self, asker: Asker, order: Order) {
        // Refused or without effect, some of them: nothing is told then.
        let _ = self.playbacks.run(asker, order, s(self.now));
    }

    /// Something happens in the channel, or nothing.
    fn act(&mut self) {
        let media = PlaybackMedia::ALL[self.dice.below(2)];
        let who = [ALICE, BOB, CAROL][self.dice.below(3)];
        let numbers = self.numbers();
        let one = self.dice.pick(&numbers).unwrap_or(1);
        let two = self.dice.pick(&numbers);
        match self.dice.below(40) {
            0..=5 => {
                let count = 1 + self.dice.below(70);
                let entry = NewEntry {
                    deck: deck(media),
                    ..new_entry(who, 1)
                };
                let _ = self.playbacks.add_playlist(vec![entry; count], s(self.now));
            }
            6..=21 => self.ask(admin(ADMIN), move_before(one, two)),
            22 => self.ask(admin(ADMIN), move_before(one, None)),
            23..=27 => self.ask(member(who), control(one, PlaybackAction::Remove)),
            28..=29 => self.ask(admin(ADMIN), control(one, PlaybackAction::Skip)),
            30 => self.ask(member(who), Order::Clear(deck(media))),
            31 if self.dice.below(4) == 0 => self.ask(admin(ADMIN), Order::Stop(deck(media))),
            32 => {
                let gone = numbers.iter().filter(|_| self.dice.below(20) == 0);
                let gone = gone.map(|entry| id(*entry)).collect();
                self.playbacks.remove(&gone, s(self.now));
            }
            // Bob stays: the channel is never empty.
            33..=34 if who != BOB => {
                self.playbacks.left(user(who), s(self.now));
                self.readers.remove(&who);
            }
            35..=37 if who != BOB => self.sits(who),
            38 => self.ask(
                admin(ADMIN),
                Order::Fetch {
                    channel: channel(1),
                },
            ),
            // The music that loads for too long is given up.
            _ => {
                self.now += 7;
                self.playbacks.expire(s(self.now));
            }
        }
    }

    fn sits(&mut self, id: u64) {
        self.readers.remove(&id);
        self.playbacks
            .seated(who(id), (channel(1), false), s(self.now));
    }
}

/// F519, F562: 1,000 changes at random; after each of them, everyone who
/// follows the queues has the same ones as the server, the clients that came
/// in the middle included.
#[test]
fn everyone_has_the_same_queues_after_any_changes() {
    let mut rig = Rig {
        playbacks: open_playbacks(),
        dice: Dice(0x2545_F491_4F6C_DD1D),
        now: 0,
        readers: BTreeMap::new(),
        told: BTreeMap::new(),
    };
    [ALICE, BOB].into_iter().for_each(|id| rig.sits(id));
    let channel = channel(1);
    rig.ask(admin(ADMIN), Order::Fetch { channel });
    rig.deliver();
    let (mut steps, mut longest) = (0, 0);
    while rig.told.values().sum::<usize>() < 1_000 {
        steps += 1;
        // Several at once now and then: a deadline, then a request.
        for _ in 0..=rig.dice.below(2) {
            rig.act();
        }
        rig.deliver();
        for media in PlaybackMedia::ALL {
            let queue = rig.playbacks.queues.get(&deck(media));
            let expected = queue.map(Queue::told_queue).unwrap_or_default();
            longest = longest.max(expected.as_slice().len());
            for (id, reader) in &rig.readers {
                let known = reader.0.get(&media);
                assert_eq!(known, Some(&expected), "user {id}, step {steps}");
            }
        }
    }
    let kinds: Vec<_> = rig.told.iter().filter(|(_, count)| **count > 10).collect();
    assert_eq!(kinds.len(), 4, "{:?} in {steps} steps", rig.told);
    assert!(longest > 150, "{longest}");
}

/// F519: someone who arrives while a playlist is being added gets a whole
/// queue, neither twice nor without its end, whichever is first.
#[test]
fn an_arrival_in_the_middle_of_an_addition_misses_nothing() {
    for arrives_first in [true, false] {
        let mut playbacks = alice_launched();
        let mut reader = Reader::default();
        let playlist = vec![new_entry(ALICE, 1); 99];
        if arrives_first {
            playbacks.seated(who(CAROL), (channel(1), false), s(1));
            playbacks.add_playlist(playlist, s(1)).unwrap();
        } else {
            playbacks.add_playlist(playlist, s(1)).unwrap();
            playbacks.seated(who(CAROL), (channel(1), false), s(1));
        }
        // Told together.
        let untold = playbacks.take_untold();
        for (deck, changes) in untold.queues {
            let messages = change_messages(deck, changes.told());
            messages.iter().for_each(|message| reader.hear(message));
        }
        assert_eq!(reader.0.len(), 0, "differences with nothing");
        assert_eq!(untold.asked, [(user(CAROL), channel(1))]);
        let whole = playbacks.whole(channel(1), s(1));
        whole.iter().for_each(|message| reader.hear(message));
        let queue = reader.0[&PlaybackMedia::Video].as_slice();
        assert_eq!(queue.len(), 99);
        assert_eq!(
            queue,
            playbacks.queues[&videos_of(1)].told_queue().as_slice()
        );
    }
}

/// F519: 200 entries whose titles and nicknames are the longest: every message
/// fits in a frame, whether they are added, told whole or removed.
#[test]
fn the_longest_queue_fits_in_the_frames() {
    let mut playbacks = open_playbacks();
    for id in [ALICE, BOB] {
        playbacks.seated(who(id), (channel(1), false), s(0));
    }
    let entry = |requester| NewEntry {
        requester: PlaybackRequester {
            user_id: user(requester),
            nickname: Nickname::new("😀".repeat(MAX_NICKNAME_CHARS)).unwrap(),
        },
        title: PreviewTitle::new("😀".repeat(MAX_PREVIEW_TITLE_CHARS)).unwrap(),
        length: PlaybackDuration::new(MAX_PLAYBACK_MS).ok(),
        ..new_entry(requester, 1)
    };
    let _ = playbacks.take_untold();
    let mut told = Vec::new();
    let mut tell = |playbacks: &mut Playbacks| {
        for (deck, changes) in playbacks.take_untold().queues {
            told.extend(change_messages(deck, changes.told()));
        }
    };
    for requester in [ALICE, BOB] {
        let added = playbacks.add_playlist(vec![entry(requester); 200], s(0));
        assert_eq!(added.unwrap().count.get(), 100);
        tell(&mut playbacks);
    }
    let whole = playbacks.whole(channel(1), s(0));
    playbacks
        .run(admin(CAROL), Order::Clear(videos_of(1)), s(1))
        .unwrap();
    tell(&mut playbacks);
    let size = |message| serde_json::to_string(message).unwrap().len();
    let largest = told.iter().chain(&whole).map(size).max().unwrap();
    assert!(largest <= MAX_FRAME_BYTES, "{largest} bytes");
    assert!(largest > MAX_FRAME_BYTES / 2, "{largest}: not the heaviest");
}
