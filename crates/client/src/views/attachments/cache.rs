//! Picture cache of a panel (T75, fallback 1 retained): it keeps only
//! the pictures the panel's last draw asked for. In the thread, those are of
//! the rows its list rendered: the visible ones, plus rows of its overdraw
//! (600 pt) when it lays them out to measure them. A thread at rest asks
//! for the visible pictures only (2 of 200 in the T83 measures). It is
//! set on each image (`img(..).image_cache(..)`), never around the list.
//!
//! The panels of the window are drawn apart, and one that GPUI replays asks
//! for nothing: each has its cache, swept by its own draws, over the pictures
//! of the whole window (`store`), so that one drawn by two of them is decoded
//! once.
//!
//! The rule of what stays is `Retention`, in `client-core`; so are the
//! decoding of a still picture and the frames of a GIF, decoded one at a
//! time on their own thread. Here are only the GPUI side: decoding off
//! the interface thread, the frame of a GIF replaced in place, and each
//! image removed from the atlas once, during a draw of the window or when
//! it closes.

mod store;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Entity, EntityId, ImageCache, ImageCacheError, RenderImage, Resource,
    SharedString, Window,
};

use store::PictureStore;
pub(crate) use store::{Source, SourceKind};

/// The pictures one panel draws.
pub(crate) struct PictureCache {
    store: Entity<PictureStore>,
    /// View of the panel, told when one of its pictures is ready.
    panel: EntityId,
}

/// The pictures of the window, from which each panel gets its cache.
pub(crate) struct Pictures(Entity<PictureStore>);

impl Pictures {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self(PictureStore::new(cx))
    }

    /// Cache of the panel drawn by the view `panel`.
    pub(crate) fn cache(&self, panel: EntityId, cx: &mut App) -> Entity<PictureCache> {
        let store = self.0.clone();
        cx.new(|_| PictureCache { store, panel })
    }

    /// The bytes of the last screen; a picture no longer offered leaves
    /// once no draw asks for it.
    pub(crate) fn set_sources(&self, sources: HashMap<SharedString, Source>, cx: &mut App) {
        self.0.update(cx, |store, _| store.set_sources(sources));
    }
}

impl PictureCache {
    /// Start of a draw of the panel: what its previous draw did not ask for
    /// leaves. If something waits to leave after this draw, one more is asked
    /// for.
    pub(crate) fn sweep(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let cache = this.read(cx);
        let (store, panel) = (cache.store.clone(), cache.panel);
        PictureStore::sweep(&store, panel, window, cx);
        let store = store.downgrade();
        window.on_next_frame(move |_, cx| {
            if let Some(store) = store.upgrade()
                && store.read(cx).has_stale(panel)
            {
                cx.notify(panel);
            }
        });
    }

    /// The panel is off the screen: its pictures leave.
    pub(crate) fn leave(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let cache = this.read(cx);
        let (store, panel) = (cache.store.clone(), cache.panel);
        PictureStore::leave(&store, panel, window, cx);
    }

    #[cfg(any(feature = "measure", all(test, target_os = "macos")))]
    /// Pictures held in the window, for the measures.
    pub(crate) fn len(&self, cx: &App) -> usize {
        self.store.read(cx).len()
    }

    #[cfg(any(feature = "measure", all(test, target_os = "macos")))]
    /// Is the picture of `key` ready to be painted? For the measures.
    pub(crate) fn is_ready(&self, key: &SharedString, cx: &App) -> bool {
        self.store.read(cx).is_ready(key)
    }

    /// Sides of the picture of `key` as decoded (the file's own, not the
    /// announced ones), once it is.
    pub(crate) fn decoded_size(&self, key: &SharedString, cx: &App) -> Option<(u64, u64)> {
        self.store.read(cx).decoded_size(key)
    }
}

impl ImageCache for PictureCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let Resource::Embedded(key) = resource else {
            return Some(Err(ImageCacheError::Asset(SharedString::default())));
        };
        let panel = self.panel;
        self.store
            .update(cx, |store, cx| store.load(key, panel, window, cx))
    }
}
