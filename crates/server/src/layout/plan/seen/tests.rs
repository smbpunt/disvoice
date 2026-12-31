use super::super::tests::{cat, chan, layout};
use super::*;

/// The layout without channel 2 (first of category 1) and channel 5, the only
/// one of category 2, which goes with it.
fn seen() -> Layout {
    let mut seen = layout();
    let hidden = [chan(2), chan(5)];
    seen.channels
        .retain(|channel| !hidden.contains(&channel.id));
    seen.categories.retain(|category| category.id != cat(2));
    seen
}

fn moved(channel_id: ChannelId, category: Option<u64>, position: u32) -> LayoutEdit {
    LayoutEdit::MoveChannel {
        channel_id,
        category_id: category.map(cat),
        position: Position(position),
    }
}

/// F599: the place asked for is one among what is seen; what is hidden stays
/// before what it was before.
#[test]
fn a_place_is_counted_among_what_is_seen() {
    let meant = |edit: LayoutEdit| edit.on_whole(&layout(), &seen());
    // Seen: 3, 4; whole: 2 (hidden), 3, 4.
    assert_eq!(
        meant(moved(chan(4), Some(1), 0)),
        Ok(moved(chan(4), Some(1), 1))
    );
    assert_eq!(
        meant(moved(chan(1), Some(1), 1)),
        Ok(moved(chan(1), Some(1), 2))
    );
    assert_eq!(
        meant(moved(chan(1), Some(1), 9)),
        Ok(moved(chan(1), Some(1), 3))
    );
    let category = |position| LayoutEdit::MoveCategory {
        category_id: cat(1),
        position: Position(position),
    };
    assert_eq!(meant(category(0)), Ok(category(1)));
    // Whoever sees everything means what they say.
    for position in 0..3 {
        let edit = moved(chan(3), Some(1), position);
        assert_eq!(edit.clone().on_whole(&layout(), &layout()), Ok(edit));
    }
}

/// F599: what is hidden does not exist, and a category that holds some of it
/// is not deleted.
#[test]
fn a_category_that_hides_a_channel_stays() {
    let delete = |id| LayoutEdit::DeleteCategory {
        category_id: cat(id),
    };
    let asked = |id, seen: &Layout| delete(id).on_whole(&layout(), seen);
    assert_eq!(asked(1, &seen()), Err(LayoutError::HoldsHidden));
    assert_eq!(asked(2, &seen()), Err(LayoutError::NotFound));
    assert_eq!(asked(1, &layout()), Ok(delete(1)));
    let hidden = moved(chan(2), None, 0).on_whole(&layout(), &seen());
    assert_eq!(hidden, Err(LayoutError::NotFound));
}
