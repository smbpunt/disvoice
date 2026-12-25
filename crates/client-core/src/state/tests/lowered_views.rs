//! My views served less than I ask, on a slow connection (F487).

use disvoice_protocol::{ServedView, ServedViews, VideoEvent, VideoSlot, ViewMark, ViewVersion};

use super::*;

fn served(views: &[(u8, ViewVersion)]) -> ServerMessage {
    let view = |(mark, version): &(u8, ViewVersion)| ServedView {
        slot: VideoSlot::new(u64::from(*mark)).unwrap(),
        mark: ViewMark(*mark),
        version: *version,
    };
    let views = ServedViews::new(views.iter().map(view).collect()).unwrap();
    ServerMessage::Video(VideoEvent::VideoViewsServed { views })
}

/// The last list counts, through a refreshed view included; a view that is not
/// in it is served as asked, and so is a slot given to another video since.
#[test]
fn the_last_list_of_lowered_views_is_kept() {
    let mut state = ServerState::from_welcome(&welcome());
    let of = |state: &ServerState, slot: u64, mark| {
        state.lowered_view(VideoSlot::new(slot).unwrap(), ViewMark(mark))
    };
    assert_eq!(of(&state, 0, 0), None);
    state.apply(&served(&[
        (0, ViewVersion::Light),
        (3, ViewVersion::Paused),
    ]));
    let server = welcome().server;
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert_eq!(of(&state, 0, 0), Some(ViewVersion::Light));
    assert_eq!(of(&state, 3, 3), Some(ViewVersion::Paused));
    assert_eq!(of(&state, 0, 1), None, "another video since");
    assert_eq!(of(&state, 4, 4), None);
    state.apply(&served(&[(3, ViewVersion::Light)]));
    assert_eq!(of(&state, 0, 0), None);
    assert_eq!(of(&state, 3, 3), Some(ViewVersion::Light));
    state.apply(&served(&[]));
    assert_eq!(of(&state, 3, 3), None);
}
