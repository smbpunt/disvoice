use disvoice_protocol::FileId;

use super::*;

fn file(id: u64) -> PictureId {
    PictureId::File(FileId::new(id).unwrap_or_else(|error| panic!("{error}")))
}

fn place(channel: u64) -> Place {
    let channel = ChannelId::new(channel).unwrap_or_else(|error| panic!("{error}"));
    (ServerId(1), channel)
}

fn bytes(len: usize) -> Arc<[u8]> {
    vec![7; len].into()
}

#[test]
fn a_thumbnail_near_the_visible_zone_is_fetched_once() {
    let mut thumbnails = Thumbnails::default();
    assert_eq!(
        thumbnails.show(place(1), &[file(1), file(2)]),
        [file(1), file(2)]
    );
    assert_eq!(thumbnails.get(&file(1)), Loaded::Waiting);
    assert!(thumbnails.show(place(1), &[file(2), file(1)]).is_empty());
    thumbnails.arrived(place(1), &file(1), bytes(10));
    assert!(matches!(thumbnails.get(&file(1)), Loaded::Ready(_)));
    assert!(thumbnails.show(place(1), &[file(1), file(3)]) == [file(3)]);
}

#[test]
fn another_thread_forgets_the_thumbnails() {
    let mut thumbnails = Thumbnails::default();
    thumbnails.show(place(1), &[file(1)]);
    thumbnails.arrived(place(1), &file(1), bytes(10));
    thumbnails.show(place(1), &[file(1), file(2)]);
    // Leaving: the thumbnail still on its way is to cancel.
    assert_eq!(thumbnails.follow(Some(place(2))), [file(2)]);
    assert_eq!(thumbnails.kept_bytes(), 0);
    assert!(thumbnails.is_empty());
    // A late arrival for the former thread is dropped.
    thumbnails.arrived(place(1), &file(1), bytes(10));
    assert_eq!(thumbnails.get(&file(1)), Loaded::Waiting);
    assert!(thumbnails.follow(None).is_empty());
    assert_eq!(thumbnails.place(), None);
}

/// Beyond the budget, the oldest thumbnails no longer shown leave; those
/// shown always stay.
#[test]
fn the_budget_evicts_the_oldest_not_shown() {
    let mut thumbnails = Thumbnails::default();
    let piece = 3 * 1024 * 1024;
    for id in 1..=4 {
        thumbnails.show(place(1), &[file(id)]);
        thumbnails.arrived(place(1), &file(id), bytes(piece));
    }
    // 12 MiB asked for, 8 MiB of budget: the first two left.
    assert_eq!(thumbnails.get(&file(1)), Loaded::Waiting);
    assert!(matches!(thumbnails.get(&file(4)), Loaded::Ready(_)));
    assert!(thumbnails.kept_bytes() <= BUDGET);
    // Shown thumbnails stay, even over the budget.
    let shown: Vec<PictureId> = (10..15).map(file).collect();
    thumbnails.show(place(1), &shown);
    for id in &shown {
        thumbnails.arrived(place(1), id, bytes(piece));
    }
    assert!(
        shown
            .iter()
            .all(|id| matches!(thumbnails.get(id), Loaded::Ready(_)))
    );
}

/// A failed thumbnail is not asked for again within the session (a
/// refused token must not be sent five times), but is with the next.
#[test]
fn a_failed_thumbnail_waits_for_the_next_session() {
    let mut thumbnails = Thumbnails::default();
    thumbnails.near(place(1), &[file(1), file(2)]);
    let all = |_: &PictureId| true;
    assert_eq!(thumbnails.refresh(place(1), all), [file(1), file(2)]);
    thumbnails.failed(place(1), &file(1));
    assert_eq!(thumbnails.get(&file(1)), Loaded::Missing);
    assert!(thumbnails.refresh(place(1), all).is_empty());
    thumbnails.renewed(ServerId(2));
    assert!(thumbnails.refresh(place(1), all).is_empty());
    thumbnails.renewed(ServerId(1));
    assert_eq!(thumbnails.refresh(place(1), all), [file(1)]);
}

/// A reloaded thread (reset, new session) asks again for the pictures
/// near its visible zone once their messages are back; those on their
/// way when they left are cancelled.
#[test]
fn a_reloaded_thread_asks_again_for_what_it_shows() {
    let mut thumbnails = Thumbnails::default();
    thumbnails.near(place(1), &[file(1), file(2)]);
    thumbnails.refresh(place(1), |_| true);
    thumbnails.arrived(place(1), &file(1), bytes(10));
    assert_eq!(thumbnails.retain(|_| false), [file(2)]);
    assert!(thumbnails.refresh(place(1), |_| false).is_empty());
    assert_eq!(thumbnails.refresh(place(1), |_| true), [file(1), file(2)]);
}

#[test]
fn a_removed_file_leaves() {
    let mut thumbnails = Thumbnails::default();
    thumbnails.show(place(1), &[file(1), file(2)]);
    thumbnails.arrived(place(1), &file(1), bytes(10));
    thumbnails.arrived(place(1), &file(2), bytes(10));
    assert!(thumbnails.retain(|id| *id != file(1)).is_empty());
    assert_eq!(thumbnails.get(&file(1)), Loaded::Waiting);
    assert_eq!(thumbnails.kept_bytes(), 10);
}
