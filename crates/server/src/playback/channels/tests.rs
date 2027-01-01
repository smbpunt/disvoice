//! Seats, rights and refusals, over several channels; the clock is moved by
//! hand.

use crate::rights::fixtures::Rank;
use disvoice_protocol::{
    ChannelType, PlaybackAction, PlaybackDuration, PlaybackEvent, PlaybackMedia, PlaybackOutcome,
    PlaybackPosition, PlaybackRequester, PlaybackState, PlaylistId, PreviewTitle, QueuePlace,
    ServerMessage, VideoId,
};

use super::*;
use crate::channel_settings::{OwnSettings, fixtures};
use crate::playback::handle::{Added, Addition, NewEntry, Order, Played, Playlist};
use crate::playback::notes::NoteOrder;
use crate::playback::reports::Finding;
use crate::rights::Powers;
use crate::rights::table_of;

const ALICE: u64 = 1;
const BOB: u64 = 2;
const CAROL: u64 = 3;

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// The videos of this channel.
fn videos_of(place: u64) -> Deck {
    Deck {
        channel: channel(place),
        media: PlaybackMedia::Video,
    }
}

/// First session of this user.
fn who(id: u64) -> Participant {
    let user = user(id);
    Participant { user, serial: id }
}

fn member(id: u64) -> Asker {
    let (who, powers) = (who(id), Powers::member());
    Asker { who, powers }
}

fn admin(id: u64) -> Asker {
    let (who, powers) = (who(id), Powers::admin());
    Asker { who, powers }
}

fn new_entry(requester: u64, place: u64) -> NewEntry {
    NewEntry {
        requester: PlaybackRequester {
            user_id: user(requester),
            nickname: Nickname::new("alice").unwrap(),
        },
        deck: videos_of(place),
        text_channel: channel(9),
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new("Un titre").unwrap(),
        length: None,
    }
}

impl Playbacks {
    /// Launches this entry alone; its place.
    fn add(&mut self, new: NewEntry, now: Duration) -> Result<QueuePlace, AddRefusal> {
        self.place(new, None, now)
    }

    /// Launches the entries of a playlist without a name.
    fn add_playlist(&mut self, entries: Vec<NewEntry>, now: Duration) -> Result<Added, AddRefusal> {
        let id = PlaylistId::new("PLune-liste").unwrap();
        let playlist = Some(Playlist { id, title: None });
        self.add_all(Addition { entries, playlist }, now)
    }
}

/// Nothing plays; everyone may launch in these channels, as the last table
/// says.
fn open_playbacks() -> Playbacks {
    let mut playbacks = Playbacks::default();
    let voice = |id| fixtures::channel(id, ChannelType::Voice, OwnSettings::default());
    let layout = fixtures::open_layout([1, 2, 3].map(voice).to_vec());
    let members: Vec<_> = (1..=20).map(|id| (id, Rank::Member)).collect();
    playbacks.follow(table_of(1, &members, layout), s(0));
    playbacks
}

/// Alice and Bob in channel 1, Carol in channel 2; Alice launched entry 1.
fn alice_launched() -> Playbacks {
    let mut playbacks = open_playbacks();
    for (id, place) in [(ALICE, 1), (BOB, 1), (CAROL, 2)] {
        playbacks.seated(who(id), (channel(place), false), s(0));
    }
    let place = playbacks.add(new_entry(ALICE, 1), s(0)).unwrap();
    assert_eq!(place.get(), 0);
    let _ = playbacks.take_untold();
    playbacks
}

fn id(entry: u64) -> PlaybackEntryId {
    PlaybackEntryId::new(entry).unwrap()
}

fn control(entry: u64, action: PlaybackAction) -> Order {
    let entry_id = id(entry);
    Order::Control { entry_id, action }
}

fn move_before(entry: u64, before: Option<u64>) -> Order {
    let (entry_id, before) = (id(entry), before.map(id));
    Order::Move { entry_id, before }
}

fn watch(entry: u64) -> Order {
    let entry_id = id(entry);
    Order::Watch { entry_id }
}

fn plays(entry: u64) -> Order {
    let played = Played {
        length: PlaybackDuration::new(100_000).unwrap(),
        position: PlaybackPosition::new(0).unwrap(),
    };
    let entry_id = id(entry);
    Order::Plays { entry_id, played }
}

/// Entries of every channel, with their channel.
fn entries(playbacks: &Playbacks) -> Vec<(u64, u64)> {
    let launched = playbacks.launched();
    let pair = |one: Launched| (one.deck.channel.get(), one.entry_id.get());
    launched.map(pair).collect()
}

fn state(playbacks: &Playbacks, place: u64, now: u64) -> Option<PlaybackState> {
    let playing = playbacks.playing(s(now));
    let mut here = playing
        .iter()
        .filter(|one| one.channel_id == channel(place));
    here.next().map(|one| one.current.clock.state)
}

/// Did it change anything to tell?
fn silent(playbacks: &mut Playbacks) -> bool {
    let untold = playbacks.take_untold();
    untold.current.is_empty()
        && untold.queues.is_empty()
        && untold.stopped.is_empty()
        && untold.asked.is_empty()
        && untold.all.is_empty()
        && untold.notes.is_empty()
}

const FORBIDDEN: Result<(), ErrorCode> = Err(ErrorCode::Forbidden);
const NOT_THERE: Result<(), ErrorCode> = Err(ErrorCode::InvalidState);

/// F522: who controls, from where; the requester who left loses it to those
/// inside, and takes it over when they come back.
#[test]
fn the_requester_controls_and_those_inside_once_they_left() {
    let mut playbacks = alice_launched();
    let seek = |seconds: u64| {
        let position_ms = PlaybackPosition::new(seconds * 1000).unwrap();
        control(1, PlaybackAction::Seek { position_ms })
    };
    let mut try_seek = |asker, now| playbacks.run(asker, seek(now), s(now));
    assert_eq!(try_seek(member(ALICE), 1), Ok(()));
    assert_eq!(try_seek(member(BOB), 2), FORBIDDEN);
    assert_eq!(try_seek(member(CAROL), 3), FORBIDDEN);
    assert_eq!(try_seek(admin(CAROL), 4), Ok(()), "from outside too");
    playbacks.left(user(ALICE), s(5));
    let mut try_seek = |asker, now| playbacks.run(asker, seek(now), s(now));
    assert_eq!(try_seek(member(BOB), 6), Ok(()));
    assert_eq!(try_seek(member(ALICE), 7), FORBIDDEN, "from outside");
    playbacks.seated(who(ALICE), (channel(1), false), s(8));
    let mut try_seek = |asker, now| playbacks.run(asker, seek(now), s(now));
    assert_eq!(try_seek(member(BOB), 9), FORBIDDEN);
    assert_eq!(try_seek(member(ALICE), 10), Ok(()));
}

/// A session replaced by another no longer acts from the channel.
#[test]
fn a_replaced_session_is_no_longer_there() {
    let mut playbacks = alice_launched();
    let serial = 77;
    let newer = Participant {
        user: user(ALICE),
        serial,
    };
    playbacks.seated(newer, (channel(1), false), s(1));
    let skip = control(1, PlaybackAction::Skip);
    assert_eq!(playbacks.run(member(ALICE), skip, s(2)), FORBIDDEN);
    assert_eq!(playbacks.run(member(ALICE), watch(1), s(2)), NOT_THERE);
    let powers = Powers::member();
    let newer = Asker { who: newer, powers };
    assert_eq!(playbacks.run(newer, watch(1), s(2)), Ok(()));
}

/// F523: an entry that is over, or that never was, makes the request succeed
/// without effect, whoever asks.
#[test]
fn a_request_that_comes_too_late_changes_nothing() {
    let mut playbacks = alice_launched();
    playbacks.add(new_entry(ALICE, 1), s(0)).unwrap();
    let skip = || control(1, PlaybackAction::Skip);
    assert_eq!(playbacks.run(member(ALICE), skip(), s(1)), Ok(()));
    assert_eq!(entries(&playbacks), [(1, 2)]);
    let _ = playbacks.take_untold();
    for late in [
        skip(),
        watch(1),
        plays(1),
        control(99, PlaybackAction::Skip),
    ] {
        for asker in [member(ALICE), member(BOB), member(CAROL), admin(BOB)] {
            assert_eq!(playbacks.run(asker, late.clone(), s(2)), Ok(()));
        }
    }
    assert_eq!(entries(&playbacks), [(1, 2)]);
    assert!(silent(&mut playbacks));
}

/// F523: only its removal acts on an entry that waits.
#[test]
fn an_entry_that_waits_is_only_removed() {
    let mut playbacks = alice_launched();
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    let _ = playbacks.take_untold();
    let skip = control(2, PlaybackAction::Skip);
    assert_eq!(playbacks.run(member(BOB), skip, s(1)), Ok(()));
    assert_eq!(playbacks.run(member(BOB), watch(2), s(1)), Ok(()));
    assert!(silent(&mut playbacks));
    let remove = || control(2, PlaybackAction::Remove);
    assert_eq!(playbacks.run(member(ALICE), remove(), s(1)), FORBIDDEN);
    assert_eq!(playbacks.run(member(BOB), remove(), s(1)), Ok(()));
    assert_eq!(entries(&playbacks), [(1, 1)]);
}

/// F534: a player is only that of someone of the channel, who watches.
#[test]
fn the_players_are_those_of_the_channel() {
    let mut playbacks = alice_launched();
    assert_eq!(playbacks.run(member(CAROL), watch(1), s(1)), NOT_THERE);
    assert_eq!(playbacks.run(admin(CAROL), watch(1), s(1)), NOT_THERE);
    assert_eq!(playbacks.run(member(CAROL), plays(1), s(1)), NOT_THERE);
    assert_eq!(playbacks.run(member(BOB), plays(1), s(1)), NOT_THERE);
    let entry_id = id(1);
    let unwatch = Order::Unwatch { entry_id };
    assert_eq!(playbacks.run(member(CAROL), unwatch, s(1)), Ok(()));
    assert!(silent(&mut playbacks));
    assert_eq!(playbacks.run(member(BOB), watch(1), s(2)), Ok(()));
    assert_eq!(playbacks.run(member(BOB), plays(1), s(3)), Ok(()));
    assert_eq!(state(&playbacks, 1, 3), Some(PlaybackState::Playing));
    // Moving to another channel is leaving this one.
    playbacks.seated(who(BOB), (channel(2), false), s(4));
    assert_eq!(state(&playbacks, 1, 4), Some(PlaybackState::Waiting));
}

/// F524, F543: `clear`, `stop` and the reading of a queue.
#[test]
fn the_requests_on_a_channel_check_who_asks() {
    let mut playbacks = alice_launched();
    let clear = || Order::Clear(videos_of(1));
    let stop = || Order::Stop(videos_of(1));
    let fetch = || Order::Fetch {
        channel: channel(1),
    };
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    playbacks.add(new_entry(ALICE, 1), s(0)).unwrap();
    for order in [clear(), stop(), fetch()] {
        assert_eq!(playbacks.run(member(CAROL), order, s(1)), FORBIDDEN);
    }
    assert_eq!(playbacks.run(member(BOB), stop(), s(1)), FORBIDDEN);
    assert_eq!(playbacks.run(member(BOB), fetch(), s(1)), Ok(()));
    assert_eq!(playbacks.run(member(ALICE), clear(), s(1)), Ok(()));
    assert_eq!(entries(&playbacks), [(1, 1), (1, 2)], "only their own");
    assert_eq!(playbacks.run(admin(CAROL), clear(), s(1)), Ok(()));
    assert_eq!(entries(&playbacks), [(1, 1)], "what plays goes on");
    assert_eq!(playbacks.run(admin(CAROL), stop(), s(1)), Ok(()));
    assert_eq!(entries(&playbacks), []);
    let _ = playbacks.take_untold();
    for order in [clear(), stop()] {
        assert_eq!(playbacks.run(admin(CAROL), order, s(2)), Ok(()));
    }
    assert!(silent(&mut playbacks), "nothing plays, nothing changes");
}

/// F519, F525: launched by someone who still is in the channel, each queue on
/// its own; an empty channel loses its queue after the grace.
#[test]
fn each_channel_has_its_queue_and_its_end() {
    let mut playbacks = alice_launched();
    let away = playbacks.add(new_entry(ALICE, 2), s(0));
    assert_eq!(away, Err(AddRefusal::NotInChannel));
    assert_eq!(playbacks.add(new_entry(CAROL, 2), s(0)).unwrap().get(), 0);
    playbacks.left(user(CAROL), s(10));
    assert_eq!(playbacks.deadline(), Some(s(40)));
    playbacks.expire(s(39));
    assert_eq!(entries(&playbacks), [(1, 1), (2, 2)]);
    let _ = playbacks.take_untold();
    playbacks.expire(s(40));
    assert_eq!(entries(&playbacks), [(1, 1)]);
    let untold = playbacks.take_untold();
    assert_eq!(untold.current, [videos_of(2)].into());
    assert!(untold.queues.keys().eq(&[videos_of(2)]));
    assert_eq!(playbacks.deadline(), None);
}

/// F534: a late wake-up shifts nothing: the end is that of the entry.
#[test]
fn what_is_due_happens_at_its_own_time() {
    let mut playbacks = alice_launched();
    playbacks.run(member(ALICE), watch(1), s(0)).unwrap();
    playbacks.run(member(ALICE), plays(1), s(0)).unwrap();
    assert_eq!(playbacks.deadline(), Some(s(100)));
    playbacks.expire(s(99));
    assert_eq!(entries(&playbacks), [(1, 1)]);
    playbacks.expire(s(500));
    assert_eq!(entries(&playbacks), []);
}

/// F541: the entries that are no longer allowed go, the others stay.
#[test]
fn the_entries_no_longer_allowed_are_removed() {
    let mut playbacks = alice_launched();
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    playbacks.add(new_entry(CAROL, 2), s(0)).unwrap();
    playbacks.remove(&HashSet::from([id(1), id(3), id(88)]), s(1));
    assert_eq!(entries(&playbacks), [(1, 2)]);
    assert_eq!(state(&playbacks, 1, 1), Some(PlaybackState::Waiting));
}

fn blocked(entry: u64) -> Order {
    Order::Refuses {
        entry_id: id(entry),
        finding: Finding::Blocked,
    }
}

/// F536: the requester, or an admin who watches, alone; the others all
/// together. Whoever is elsewhere, or does not watch, says nothing.
#[test]
fn who_passes_a_refused_video() {
    for asker in [member(ALICE), admin(BOB)] {
        let mut playbacks = alice_launched();
        for watcher in [member(ALICE), member(BOB)] {
            playbacks.run(watcher, watch(1), s(1)).unwrap();
        }
        assert_eq!(playbacks.run(admin(CAROL), blocked(1), s(2)), NOT_THERE);
        assert_eq!(playbacks.run(asker, blocked(1), s(2)), Ok(()));
        assert_eq!(entries(&playbacks), [], "{asker:?}");
        let untold = playbacks.take_untold();
        let refused = NoteOrder::Correct {
            entry_id: id(1),
            outcome: PlaybackOutcome::Blocked,
        };
        assert_eq!(untold.notes, [(videos_of(1), refused)]);
        // Too late for the other one: nothing to refuse, nothing to write.
        assert_eq!(playbacks.run(member(BOB), blocked(1), s(3)), Ok(()));
        assert!(silent(&mut playbacks));
    }
}

/// F536: a member alone among those who watch passes nothing, until the
/// others leave the channel; they need not say so.
#[test]
fn a_departure_leaves_the_word_to_the_others() {
    let mut playbacks = alice_launched();
    playbacks.seated(who(CAROL), (channel(1), false), s(0));
    playbacks.run(member(BOB), watch(1), s(1)).unwrap();
    assert_eq!(playbacks.run(member(CAROL), blocked(1), s(1)), NOT_THERE);
    playbacks.run(member(ALICE), watch(1), s(1)).unwrap();
    playbacks.run(member(BOB), blocked(1), s(2)).unwrap();
    assert_eq!(entries(&playbacks), [(1, 1)]);
    playbacks.left(user(ALICE), s(3));
    assert_eq!(entries(&playbacks), []);
    assert!(!silent(&mut playbacks));
}

mod apart;
mod chain;
mod follow;
mod notes;
mod order;
mod rights;
mod sound;
mod supply;
