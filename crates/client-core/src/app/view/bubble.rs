//! Webcam of someone over the screen they share, wherever I watch it (F482):
//! tile of the call view, window of its own, fullscreen.

use super::mosaic::{self, Reach};
use super::{TileStage, TileView, ViewerView};
use crate::app::model::AppModel;
use crate::app::model::bubble::BubblePlace;
use crate::app::model::share_viewer::ViewerPlace;

/// Webcam over the picture of a share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BubbleView {
    /// The webcam and its buttons.
    pub tile: TileView,
    /// Where it is in the picture, to give to
    /// [`crate::app::BubbleRoom::rect`].
    pub place: BubblePlace,
}

/// Puts the webcams over the shares that carry them.
pub(super) fn attach(model: &AppModel, viewers: &mut [ViewerView]) {
    let webcams: Vec<_> = viewers
        .iter()
        .filter_map(|viewer| {
            let share = model.share.watched.carrier(viewer.video)?;
            // The other ways to show it (large, in a window) lead to the call
            // view or beside it: they are offered there only.
            let reach = match share.place {
                ViewerPlace::Call => Reach::Everywhere,
                ViewerPlace::Window | ViewerPlace::Fullscreen(_) => Reach::HereOnly,
            };
            Some((
                share.video,
                mosaic::small_webcam(TileStage::Video, viewer, reach),
            ))
        })
        .collect();
    for (share, tile) in webcams {
        let place = model.bubble_place(share.user);
        if let Some(viewer) = viewers.iter_mut().find(|viewer| viewer.video == share) {
            viewer.bubble = Some(Box::new(BubbleView { tile, place }));
        }
    }
}
