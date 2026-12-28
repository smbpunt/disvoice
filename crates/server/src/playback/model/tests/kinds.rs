//! What a queue of music does not share with one of videos (F523).

use super::*;

/// F523: the same controls, but no player to watch and no other speed, for
/// each of its entries. Its sound comes later (T222).
#[test]
fn a_queue_of_music_has_neither_viewers_nor_speed() {
    let mut queue = music(entry(1, 1));
    queue.add(entry(2, 1)).unwrap();
    for (rank, next) in [(0, Outcome::Next), (10, Outcome::Over)] {
        assert_eq!(told(&queue, rank + 9), (PlaybackState::Loading, 0));
        let watched = queue.watch(user(1), s(rank + 1));
        assert_eq!(watched, Err(ErrorCode::InvalidState));
        let speed = PlaybackSpeed::Double;
        let faster = queue.control(PlaybackAction::SetSpeed { speed }, s(rank + 1));
        assert_eq!(faster, Err(ErrorCode::InvalidState));
        let position_ms = at(3);
        let paused = queue.control(PlaybackAction::Pause { position_ms }, s(rank + 2));
        assert_eq!(paused, Ok(Outcome::Current));
        assert_eq!(told(&queue, rank + 9), (PlaybackState::Paused, 3));
        let skipped = queue.control(PlaybackAction::Skip, s(rank + 3));
        assert_eq!(skipped, Ok(next));
    }
}
