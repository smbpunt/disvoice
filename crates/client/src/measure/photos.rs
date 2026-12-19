//! What the photo measure checks once the thread is still (T114, F300):
//! every picture of the members column, which draws all 50 members, is
//! ready in the cache at the size it is drawn; none left as initials.

use gpui::AsyncApp;
use tracing::info;

use super::scenarios::Run;
use crate::theme;
use crate::views::widgets::photo_ready;

impl Run {
    /// Pictures of the members column not ready at rest.
    pub(super) fn missing_photos(&mut self, cx: &mut AsyncApp) {
        let view = self.views.borrow().clone();
        let cache = self.parts.1.clone();
        let missing = cx
            .update(|cx| {
                let diameter = theme::current(cx).size.avatar_md;
                cache.update(cx, |cache, _| {
                    view.photos
                        .iter()
                        .filter(|(photo, _)| !photo_ready(cache, photo, diameter))
                        .count()
                })
            })
            .unwrap_or(usize::MAX);
        info!(
            photos_missing_at_stop = missing,
            photos_offered = view.photos.len(),
            no_photo_missing = missing == 0 && !view.photos.is_empty(),
        );
    }
}
