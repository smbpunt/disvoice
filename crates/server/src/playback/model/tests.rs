//! Life of the queue of a channel, with a clock moved by hand.

use disvoice_protocol::{ChannelId, PlaybackRequester, PreviewTitle, VideoId};

use super::*;

/// Position on the wire.
fn at(seconds: u64) -> PlaybackPosition {
    PlaybackPosition::new(seconds * 1000).unwrap()
}

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn length(seconds: u64) -> PlaybackDuration {
    PlaybackDuration::new(seconds * 1000).unwrap()
}

/// Entry `id` of `requester`; its note is not left yet.
fn entry(media: PlaybackMedia, id: u64, requester: u64) -> Entry {
    Entry {
        shown: PlaybackEntry {
            entry_id: PlaybackEntryId::new(id).unwrap(),
            media,
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("Un titre").unwrap(),
            requester: PlaybackRequester {
                user_id: user(requester),
                nickname: Nickname::new("alice").unwrap(),
            },
            duration_ms: None,
        },
        origin: Some(NoteOrigin::new(user(requester), ChannelId::new(1).unwrap())),
    }
}

fn video(id: u64, requester: u64) -> Entry {
    entry(PlaybackMedia::Video, id, requester)
}

/// A queue started at 0, whose videos are 1, 2 and 3.
fn queue() -> ChannelQueue {
    let mut queue = ChannelQueue::starting(video(1, 1), s(0));
    queue.add(video(2, 1)).unwrap();
    queue.add(video(3, 2)).unwrap();
    queue
}

/// The same, whose first video, of 100 s, plays from 0 for this viewer.
fn playing() -> ChannelQueue {
    let mut queue = queue();
    assert_eq!(queue.watch(user(1), s(0)), Ok(Outcome::Current));
    assert_eq!(plays(&mut queue, 1, 100, 0, 0), Ok(Outcome::Current));
    queue
}

fn plays(
    queue: &mut ChannelQueue,
    who: u64,
    long: u64,
    position: u64,
    now: u64,
) -> Result<Outcome, ErrorCode> {
    queue.plays(user(who), (length(long), at(position)), s(now))
}

/// State and position, in seconds.
fn told(queue: &ChannelQueue, now: u64) -> (PlaybackState, u64) {
    let clock = queue.told(s(now)).clock;
    (clock.state, clock.position_ms.get() / 1000)
}

fn current(queue: &ChannelQueue) -> u64 {
    queue.current().entry_id.get()
}

fn waiting(queue: &ChannelQueue) -> Vec<u64> {
    let (_, entries) = queue.told_queue();
    let entries = entries.as_slice().iter();
    entries.map(|entry| entry.entry_id.get()).collect()
}

/// F519: 50 entries, 25 for each person, the current one included; a place
/// freed is available again.
#[test]
fn the_queue_and_the_share_of_each_are_bounded() {
    let mut queue = ChannelQueue::starting(video(1, 1), s(0));
    for id in 2..=25 {
        assert_eq!(queue.add(video(id, 1)).unwrap().get(), id - 1);
    }
    assert_eq!(queue.add(video(26, 1)), Err(QueueFull));
    for id in 26..=50 {
        queue.add(video(id, 2)).unwrap();
    }
    assert_eq!(queue.entries().count(), MAX_PLAYBACK_QUEUE);
    assert_eq!(queue.add(video(51, 3)), Err(QueueFull));
    let skipped = queue.control(PlaybackAction::Skip, s(1));
    assert_eq!(skipped, Ok(Outcome::Next));
    assert_eq!(queue.add(video(51, 3)).unwrap().get(), 49);
    assert_eq!(queue.add(video(52, 1)), Err(QueueFull));
}

/// F534: `waiting`, `loading`, `playing`, then `waiting` where it was; only
/// `playing` advances.
#[test]
fn a_video_waits_for_a_player_that_plays() {
    use PlaybackState::{Loading, Playing, Waiting};
    let mut queue = queue();
    assert_eq!(told(&queue, 3600), (Waiting, 0));
    assert_eq!(queue.watch(user(1), s(3600)), Ok(Outcome::Current));
    assert_eq!(queue.watch(user(1), s(3601)), Ok(Outcome::Unchanged));
    assert_eq!(told(&queue, 7200), (Loading, 0));
    assert_eq!(
        plays(&mut queue, 1, 100, 1, 7200),
        Ok(Outcome::Current),
        "it starts where its first player is"
    );
    assert_eq!(told(&queue, 7210), (Playing, 11));
    // A second viewer changes nothing for the first.
    assert_eq!(queue.watch(user(2), s(7210)), Ok(Outcome::Unchanged));
    assert_eq!(plays(&mut queue, 2, 100, 0, 7211), Ok(Outcome::Unchanged));
    assert_eq!(told(&queue, 7211), (Playing, 12));
    assert_eq!(queue.unwatch(user(1), s(7220)), Outcome::Unchanged);
    assert_eq!(queue.unwatch(user(2), s(7220)), Outcome::Current);
    assert_eq!(told(&queue, 9000), (Waiting, 21));
    assert_eq!(queue.deadline(), None);
}

/// F534: the only one who plays leaves, the others are still opening theirs.
#[test]
fn it_loads_again_while_the_viewers_left_have_not_played() {
    let mut queue = playing();
    assert_eq!(queue.watch(user(2), s(10)), Ok(Outcome::Unchanged));
    assert_eq!(queue.unwatch(user(1), s(20)), Outcome::Current);
    assert_eq!(told(&queue, 60), (PlaybackState::Loading, 20));
    assert_eq!(plays(&mut queue, 2, 100, 21, 60), Ok(Outcome::Current));
    assert_eq!(told(&queue, 61), (PlaybackState::Playing, 22));
}

/// F523: pause, position and speed act for everyone; the second of two who do
/// the same at once changes nothing.
#[test]
fn the_controls_act_on_the_clock() {
    use PlaybackAction::{Pause, Resume, Seek, SetSpeed};
    use PlaybackState::{Paused, Playing};
    let mut queue = playing();
    let mut act = |action, now| queue.control(action, s(now)).unwrap();
    assert_eq!(
        act(
            Pause {
                position_ms: at(10)
            },
            10
        ),
        Outcome::Current
    );
    assert_eq!(act(Pause { position_ms: at(5) }, 11), Outcome::Unchanged);
    assert_eq!(
        act(
            Seek {
                position_ms: at(40)
            },
            12
        ),
        Outcome::Current
    );
    assert_eq!(
        act(
            Resume {
                position_ms: at(41)
            },
            20
        ),
        Outcome::Current
    );
    assert_eq!(act(Resume { position_ms: at(1) }, 21), Outcome::Unchanged);
    let speed = PlaybackSpeed::Double;
    assert_eq!(act(SetSpeed { speed }, 22), Outcome::Current);
    assert_eq!(act(SetSpeed { speed }, 23), Outcome::Unchanged);
    assert_eq!(act(PlaybackAction::Remove, 24), Outcome::Unchanged);
    assert_eq!(told(&queue, 24), (Playing, 47));
    assert_eq!(
        queue.deadline(),
        Some(s(22) + Duration::from_millis(28_500))
    );
    let _ = queue.control(
        Pause {
            position_ms: at(50),
        },
        s(25),
    );
    assert_eq!(told(&queue, 900), (Paused, 50));
    // The pause holds, whoever comes and goes.
    assert_eq!(queue.unwatch(user(1), s(900)), Outcome::Unchanged);
    assert_eq!(queue.watch(user(2), s(901)), Ok(Outcome::Unchanged));
    assert_eq!(told(&queue, 1000), (Paused, 50));
}

/// F523: a position at the end or past it passes to the next one, whatever
/// the action that carries it.
#[test]
fn a_position_past_the_end_passes_to_the_next_one() {
    use PlaybackAction::{Pause, Resume, Seek};
    for past in [100, 43_200] {
        let position_ms = at(past);
        for action in [Seek { position_ms }, Pause { position_ms }] {
            let mut queue = playing();
            assert_eq!(queue.control(action, s(5)), Ok(Outcome::Next));
            assert_eq!((current(&queue), waiting(&queue)), (2, vec![3]));
            assert_eq!(told(&queue, 9), (PlaybackState::Waiting, 0));
        }
        let mut queue = playing();
        let _ = queue.control(Pause { position_ms: at(9) }, s(9));
        let resumed = queue.control(Resume { position_ms }, s(99));
        assert_eq!(resumed, Ok(Outcome::Next));
    }
    // Its length is unknown: nothing says it is over.
    let mut queue = queue();
    let sought = queue.control(
        Seek {
            position_ms: at(43_200),
        },
        s(5),
    );
    assert_eq!(sought, Ok(Outcome::Current));
}

/// F524, F534: the end passes to the next entry, that nobody watches yet;
/// after the last one, nothing is left.
#[test]
fn the_end_passes_to_the_next_one_until_none_is_left() {
    let mut queue = playing();
    assert_eq!(queue.deadline(), Some(s(100)));
    assert_eq!(queue.expire(s(100)), Outcome::Next);
    assert_eq!(current(&queue), 2);
    assert_eq!(told(&queue, 500), (PlaybackState::Waiting, 0));
    assert_eq!(queue.deadline(), None, "an unwatched video never ends");
    let gone = plays(&mut queue, 1, 100, 0, 500);
    assert_eq!(
        gone,
        Err(ErrorCode::InvalidState),
        "they watched the former"
    );
    assert_eq!(
        queue.control(PlaybackAction::Skip, s(501)),
        Ok(Outcome::Next)
    );
    assert_eq!(
        queue.control(PlaybackAction::Skip, s(502)),
        Ok(Outcome::Over)
    );
}

/// F534: the length of an advertisement, then the right one; at a length
/// already passed, the entry is due to end, its note left (F539).
#[test]
fn a_wrong_length_is_corrected() {
    let mut queue = queue();
    let _ = queue.watch(user(1), s(0));
    let _ = plays(&mut queue, 1, 15, 0, 0);
    assert_eq!(queue.deadline(), Some(s(15)));
    assert_eq!(plays(&mut queue, 1, 200, 0, 10), Ok(Outcome::Current));
    assert_eq!(queue.deadline(), Some(s(200)));
    assert_eq!(queue.told(s(10)).entry.duration_ms, Some(length(200)));
    assert_eq!(plays(&mut queue, 1, 5, 0, 20), Ok(Outcome::Current));
    assert!(queue.deadline().is_some_and(|at| at <= s(20)));
    assert!(queue.take_note().is_some());
}

/// F522, F534: whoever does not watch tells nothing, and nobody moves the
/// entry by telling another position.
#[test]
fn a_report_does_not_move_the_entry() {
    let mut queue = playing();
    let stranger = plays(&mut queue, 9, 2, 0, 10);
    assert_eq!(stranger, Err(ErrorCode::InvalidState));
    assert_eq!(plays(&mut queue, 1, 100, 90, 10), Ok(Outcome::Unchanged));
    assert_eq!(told(&queue, 10), (PlaybackState::Playing, 10));
    let _ = queue.unwatch(user(1), s(10));
    let _ = queue.watch(user(1), s(10));
    assert_eq!(plays(&mut queue, 1, 100, 90, 10), Ok(Outcome::Current));
    assert_eq!(told(&queue, 10), (PlaybackState::Playing, 10));
}

/// F525: an empty channel waits 30 s, then nothing is left; a return in time
/// finds everything where it was.
#[test]
fn an_empty_channel_keeps_its_queue_for_a_while() {
    let mut queue = playing();
    let _ = queue.set_volume(PlaybackVolume::new(40).unwrap());
    let _ = queue.unwatch(user(1), s(10));
    assert_eq!(queue.emptied(s(10)), Outcome::Unchanged);
    assert_eq!(queue.deadline(), Some(s(40)));
    assert_eq!(queue.joined(s(39)), Outcome::Unchanged);
    assert_eq!(queue.deadline(), None);
    let _ = queue.watch(user(1), s(39));
    let _ = plays(&mut queue, 1, 100, 10, 39);
    assert_eq!(told(&queue, 40), (PlaybackState::Playing, 11));
    assert_eq!(queue.told_queue().0.get(), 40);
    assert_eq!(waiting(&queue), [2, 3]);
    let _ = queue.emptied(s(50));
    assert_eq!(told(&queue, 79), (PlaybackState::Waiting, 21));
    assert_eq!(queue.expire(s(80)), Outcome::Over);
}

/// F524, F526, F541: what is removed, from the waiting ones or from all.
#[test]
fn entries_are_removed_by_name() {
    let mut queue = playing();
    let of = |id| move |entry: &PlaybackEntry| entry.requester.user_id == user(id);
    assert_eq!(queue.remove_waiting(of(1)), Outcome::Queue);
    assert_eq!((current(&queue), waiting(&queue)), (1, vec![3]));
    assert_eq!(queue.remove_waiting(of(1)), Outcome::Unchanged);
    assert_eq!(queue.remove(of(9), s(5)), Outcome::Unchanged);
    assert_eq!(queue.remove(of(1), s(5)), Outcome::Next);
    assert_eq!((current(&queue), waiting(&queue)), (3, vec![]));
    assert_eq!(queue.remove(|_| true, s(6)), Outcome::Over);
    // The next ones go with the current one, not one after the other.
    let mut queue = playing();
    assert_eq!(queue.remove(of(1), s(5)), Outcome::Next);
    assert_eq!((current(&queue), waiting(&queue)), (3, vec![]));
}

/// F539: the note leaves once, when the entry really plays; never for one
/// that is skipped before.
#[test]
fn the_note_leaves_once_when_it_really_plays() {
    let mut queue = queue();
    let _ = queue.watch(user(1), s(0));
    assert!(queue.take_note().is_none());
    let _ = plays(&mut queue, 1, 100, 0, 1);
    let (origin, note) = queue.take_note().unwrap();
    assert_eq!(origin, NoteOrigin::new(user(1), ChannelId::new(1).unwrap()));
    assert_eq!(note.outcome, PlaybackOutcome::Played);
    let position_ms = at(3);
    let _ = queue.control(PlaybackAction::Pause { position_ms }, s(3));
    let _ = queue.control(PlaybackAction::Resume { position_ms }, s(4));
    assert!(queue.take_note().is_none());
    let _ = queue.control(PlaybackAction::Skip, s(5));
    assert!(queue.take_note().is_none());
}

/// F526: the volume is that of the queue, told once.
#[test]
fn the_volume_is_that_of_the_queue() {
    let mut queue = queue();
    let quiet = PlaybackVolume::new(0).unwrap();
    assert_eq!(queue.told_queue().0, PlaybackVolume::default());
    assert_eq!(queue.set_volume(quiet), Outcome::Queue);
    assert_eq!(queue.set_volume(quiet), Outcome::Unchanged);
    let _ = queue.control(PlaybackAction::Skip, s(1));
    assert_eq!(queue.told_queue().0, quiet);
}

/// F523: music shares the queue and its controls; it has no player to watch
/// and no other speed. Its sound comes later (T222).
#[test]
fn music_shares_the_queue_but_not_the_viewers() {
    let mut queue = ChannelQueue::starting(entry(PlaybackMedia::Music, 1, 1), s(0));
    queue.add(video(2, 1)).unwrap();
    assert_eq!(told(&queue, 10), (PlaybackState::Loading, 0));
    assert_eq!(queue.watch(user(1), s(1)), Err(ErrorCode::InvalidState));
    let speed = PlaybackSpeed::Double;
    let faster = queue.control(PlaybackAction::SetSpeed { speed }, s(1));
    assert_eq!(faster, Err(ErrorCode::InvalidState));
    let position_ms = at(3);
    let paused = queue.control(PlaybackAction::Pause { position_ms }, s(2));
    assert_eq!(paused, Ok(Outcome::Current));
    assert_eq!(told(&queue, 10), (PlaybackState::Paused, 3));
    assert_eq!(queue.control(PlaybackAction::Skip, s(3)), Ok(Outcome::Next));
}

/// A new nickname is carried by the entries of the person.
#[test]
fn a_new_nickname_reaches_the_entries() {
    let mut queue = queue();
    queue.rename(user(1), &Nickname::new("alicia").unwrap());
    let names = queue
        .entries()
        .map(|entry| entry.requester.nickname.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["alicia", "alicia", "alice"]);
}

mod refused;
