//! Music and videos in one queue (F519, F523).

use super::*;

/// F519, F543: mixed as they are, music and videos are told apart, each in its
/// order; the current entry is that of its kind only.
#[test]
fn each_kind_is_told_apart() {
    use PlaybackMedia::{Music, Video};
    let mut queue = ChannelQueue::starting(video(1, 1), s(0));
    for (id, media) in [(2, Music), (3, Video), (4, Music), (5, Video)] {
        queue.add(entry(media, id, 1)).unwrap();
    }
    let told = |queue: &ChannelQueue, media| {
        let current = queue.told(media, s(0));
        let waiting = queue.told_queue(media).into_inner();
        assert_eq!(waiting.len(), queue.waiting(media));
        let id = |entry: &PlaybackEntry| entry.entry_id.get();
        let current = current.map(|current| id(&current.entry));
        (current, waiting.iter().map(id).collect::<Vec<_>>())
    };
    assert_eq!(told(&queue, Video), (Some(1), vec![3, 5]));
    assert_eq!(told(&queue, Music), (None, vec![2, 4]));
    let _ = queue.control(PlaybackAction::Skip, s(1));
    assert_eq!(told(&queue, Video), (None, vec![3, 5]));
    assert_eq!(told(&queue, Music), (Some(2), vec![4]));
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
