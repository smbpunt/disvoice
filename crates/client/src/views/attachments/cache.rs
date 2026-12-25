//! Picture cache of the window (T75, fallback 1 retained): it keeps only
//! the pictures the previous draw asked for, that is those of the rows
//! the thread list rendered: the visible ones, plus rows of its overdraw
//! (600 pt) when it lays them out to measure them. A thread at rest asks
//! for the visible pictures only (2 of 200 in the T83 measures). It is
//! set on each image (`img(..).image_cache(..)`), never around the list.
//!
//! The rule of what stays is `Retention`, in `client-core`; so are the
//! decoding of a still picture and the frames of a GIF, decoded one at a
//! time on their own thread. Here are only the GPUI side: decoding off
//! the interface thread, the frame of a GIF replaced in place, and each
//! image removed from the atlas once, during a draw of the view that owns
//! the cache (`sweep`) or when the cache is released.

use std::collections::HashMap;
use std::sync::Arc;

use std::time::Duration;

use disvoice_client_core::app::{
    DisplayError, GifFrames, Offered, PictureUse, Playback, Retention, decode_photo, decode_still,
    frame_delay,
};
use gpui::{
    App, AppContext as _, AsyncWindowContext, Entity, EntityId, ImageCache, ImageCacheError,
    RenderImage, Resource, SharedString, Task, WeakEntity, Window,
};

/// Are the panels of the window drawn, or under the settings page?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panels {
    Drawn,
    Covered,
}

/// Bytes the views offer, by key, as the last screen holds them.
#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) kind: SourceKind,
}

/// How the bytes of a key are shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceKind {
    /// One still frame, bounded by its use.
    Still(PictureUse),
    /// A GIF, one frame at a time, bounded by its use.
    Animated(PictureUse),
    /// A profile picture (F300): asked for under its key followed by
    /// `@` and the side to decode it to, one image per size.
    Photo,
}

/// A picture of the cache.
enum Slot {
    /// Being decoded; dropping the task stops it.
    Loading(Task<()>),
    Ready(Arc<RenderImage>),
    Failed,
    /// A GIF playing: its frames paced by the draws, and the task that
    /// brings the next.
    Playing {
        playback: Playback<Arc<RenderImage>>,
        _player: Task<()>,
    },
}

/// A GIF whose frame was not drawn yet (window hidden or covered) looks
/// again after this long, without decoding anything meanwhile.
const UNDRAWN_WAIT: Duration = Duration::from_millis(100);

/// The window's picture cache.
pub(crate) struct PictureCache {
    this: WeakEntity<Self>,
    /// View that draws the pictures: notified when one is ready, and
    /// whose `render` sweeps the cache.
    owner: EntityId,
    sources: HashMap<SharedString, Source>,
    retention: Retention<SharedString, Slot>,
}

impl PictureCache {
    pub(crate) fn new(owner: EntityId, cx: &mut App) -> Entity<Self> {
        let cache = cx.new(|cx| Self {
            this: cx.weak_entity(),
            owner,
            sources: HashMap::new(),
            retention: Retention::default(),
        });
        cx.observe_release(&cache, |cache, cx| {
            for slot in cache.retention.drain() {
                release(slot, None, cx);
            }
        })
        .detach();
        cache
    }

    /// The bytes of the last screen; a picture no longer offered leaves
    /// once no draw asks for it.
    pub(crate) fn set_sources(&mut self, sources: HashMap<SharedString, Source>) {
        self.sources = sources;
    }

    /// Start of a draw of the owner: what the previous draw did not ask
    /// for leaves the atlas now, each image once. If something waits to
    /// leave after this draw, one more draw is asked for. While `panels` are
    /// not drawn, the pictures of their last draw stay.
    pub(crate) fn sweep(this: &Entity<Self>, panels: Panels, window: &mut Window, cx: &mut App) {
        let released = this.update(cx, |cache, _| match panels {
            Panels::Drawn => cache.retention.begin_frame(),
            Panels::Covered => cache.retention.begin_covered_frame(),
        });
        for slot in released {
            release(slot, Some(window), cx);
        }
        let cache = this.downgrade();
        window.on_next_frame(move |_, cx| {
            if let Some(cache) = cache.upgrade() {
                let cache = cache.read(cx);
                if cache.retention.has_stale() {
                    cx.notify(cache.owner);
                }
            }
        });
    }

    #[cfg(feature = "measure")]
    /// Pictures held, for the measures.
    pub(crate) fn len(&self) -> usize {
        self.retention.len()
    }

    #[cfg(feature = "measure")]
    /// Is the picture of `key` ready to be painted? For the measures.
    pub(crate) fn is_ready(&mut self, key: &SharedString) -> bool {
        match self.retention.get_mut(key) {
            Some(Slot::Ready(_)) => true,
            Some(Slot::Playing { playback, .. }) => playback.current().is_some(),
            Some(Slot::Loading(_) | Slot::Failed) | None => false,
        }
    }

    /// Sides of the picture of `key` as decoded (the file's own, not the
    /// announced ones), once it is.
    pub(crate) fn decoded_size(&self, key: &SharedString) -> Option<(u64, u64)> {
        let image = match self.retention.get(key)? {
            Slot::Ready(image) => image,
            Slot::Playing { playback, .. } => playback.current()?,
            Slot::Loading(_) | Slot::Failed => return None,
        };
        let size = image.size(0);
        let side = |pixels: gpui::DevicePixels| u64::try_from(pixels.0).unwrap_or(0);
        Some((side(size.width), side(size.height)))
    }

    fn decode(
        &self,
        key: &SharedString,
        source: &Source,
        decoder: impl FnOnce(&[u8]) -> Result<image::Frame, DisplayError> + Send + 'static,
        (window, cx): (&mut Window, &App),
    ) -> Slot {
        let bytes = Arc::clone(&source.bytes);
        let decode = cx
            .background_executor()
            .spawn(async move { decoder(&bytes) });
        let (this, owner, key) = (self.this.clone(), self.owner, key.clone());
        Slot::Loading(window.spawn(cx, async move |cx| {
            let decoded = decode.await;
            let _ = cx.update(|_, cx| {
                let _ = this.update(cx, |cache, _| cache.decoded(&key, decoded));
                cx.notify(owner);
            });
        }))
    }

    /// A decode ended: its picture takes the place of its task.
    fn decoded(&mut self, key: &SharedString, decoded: Result<image::Frame, DisplayError>) {
        let Some(slot) = self.retention.get_mut(key) else {
            return;
        };
        let ready = match decoded {
            Ok(frame) => Slot::Ready(Arc::new(RenderImage::new([frame]))),
            Err(error) => {
                tracing::info!("picture not shown: {error}");
                Slot::Failed
            }
        };
        if let Slot::Loading(task) = std::mem::replace(slot, ready) {
            // The task that brings it: let it end by itself.
            task.detach();
        }
    }

    fn play(
        &self,
        key: &SharedString,
        source: &Source,
        usage: PictureUse,
        window: &mut Window,
        cx: &App,
    ) -> Slot {
        let frames = GifFrames::stream(Arc::clone(&source.bytes), usage);
        let (this, owner, key) = (self.this.clone(), self.owner, key.clone());
        let player = window.spawn(cx, async move |cx| {
            let mut frames = frames;
            loop {
                let background = cx.background_executor().clone();
                // Nothing decoded while the frame shown waits for a draw.
                loop {
                    match wants_next(cx, &this, &key) {
                        Some(true) => break,
                        Some(false) => background.timer(UNDRAWN_WAIT).await,
                        None => return,
                    }
                }
                let (next, back) = background
                    .spawn(async move { (frames.next_frame(), frames) })
                    .await;
                frames = back;
                let Some(Ok(frame)) = next else {
                    // A damaged frame stops the GIF on the last good one;
                    // without a single frame, it shows its fallback.
                    let _ = cx.update(|_, cx| {
                        let _ = this.update(cx, |cache, _| cache.unplayable(&key));
                        cx.notify(owner);
                    });
                    break;
                };
                let delay = frame_delay(&frame);
                let image = Arc::new(RenderImage::new([frame]));
                if !shown(cx, &this, &key, image, owner) {
                    break;
                }
                background.timer(delay).await;
            }
        });
        Slot::Playing {
            playback: Playback::default(),
            _player: player,
        }
    }

    /// A GIF ended or failed: one that never showed a frame fails.
    fn unplayable(&mut self, key: &SharedString) {
        let Some(slot) = self.retention.get_mut(key) else {
            return;
        };
        if let Slot::Playing { playback, .. } = slot
            && playback.current().is_none()
        {
            *slot = Slot::Failed;
        }
    }

    /// Does the GIF of `key` take a next frame? `None` once it left.
    fn wants_next(&mut self, key: &SharedString) -> Option<bool> {
        match self.retention.get_mut(key)? {
            Slot::Playing { playback, .. } => Some(playback.wants_next()),
            Slot::Loading(_) | Slot::Ready(_) | Slot::Failed => None,
        }
    }

    /// The next frame of a GIF: the one it replaces leaves at the next
    /// sweep. `false` once the GIF left the cache.
    fn next_frame(&mut self, key: &SharedString, image: Arc<RenderImage>) -> bool {
        let Some(Slot::Playing { playback, .. }) = self.retention.get_mut(key) else {
            return false;
        };
        match playback.offer(image) {
            Offered::Taken(Some(former)) => self.retention.retire(Slot::Ready(former)),
            Offered::Taken(None) => {}
            // Not drawn meanwhile: never kept beside it.
            Offered::Refused(image) => drop(image),
        }
        true
    }
}

/// Does the GIF of `key` take a next frame? `None` once it left.
fn wants_next(
    cx: &mut AsyncWindowContext,
    cache: &WeakEntity<PictureCache>,
    key: &SharedString,
) -> Option<bool> {
    cx.update(|_, cx| {
        cache
            .update(cx, |cache, _| cache.wants_next(key))
            .ok()
            .flatten()
    })
    .ok()
    .flatten()
}

/// Hands a frame of a GIF to the cache, and has it drawn.
fn shown(
    cx: &mut AsyncWindowContext,
    cache: &WeakEntity<PictureCache>,
    key: &SharedString,
    image: Arc<RenderImage>,
    owner: EntityId,
) -> bool {
    cx.update(|_, cx| {
        let kept = cache
            .update(cx, |cache, _| cache.next_frame(key, image))
            .unwrap_or(false);
        if kept {
            cx.notify(owner);
        }
        kept
    })
    .unwrap_or(false)
}

/// A picture leaves: its image leaves the atlas, its task stops.
fn release(slot: Slot, window: Option<&mut Window>, cx: &mut App) {
    let image = match slot {
        Slot::Ready(image) => Some(image),
        Slot::Playing { playback, .. } => playback.into_frame(),
        Slot::Loading(_) | Slot::Failed => None,
    };
    if let Some(image) = image {
        cx.drop_image(image, window);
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
        if let Some(slot) = self.retention.touch(key) {
            return match slot {
                Slot::Loading(_) => None,
                Slot::Ready(image) => Some(Ok(Arc::clone(image))),
                // The frame drawn now: the player may bring the next.
                Slot::Playing { playback, .. } => {
                    playback.draw().map(|image| Ok(Arc::clone(image)))
                }
                Slot::Failed => Some(Err(ImageCacheError::Asset(SharedString::default()))),
            };
        }
        let slot = match self.sources.get(key) {
            Some(source) => match source.kind {
                SourceKind::Still(usage) => {
                    let still = move |bytes: &[u8]| decode_still(bytes, usage);
                    self.decode(key, source, still, (window, cx))
                }
                SourceKind::Animated(usage) => self.play(key, source, usage, window, cx),
                // Asked for without a size: nothing to draw.
                SourceKind::Photo => return None,
            },
            None => {
                let (source, side) = self.photo(key)?;
                let photo = move |bytes: &[u8]| decode_photo(bytes, side);
                self.decode(key, source, photo, (window, cx))
            }
        };
        self.retention.insert(key.clone(), slot);
        None
    }
}

impl PictureCache {
    /// The profile picture a key `{picture}@{side}` asks for, and the side.
    fn photo(&self, key: &SharedString) -> Option<(&Source, u32)> {
        let (picture, side) = key.rsplit_once('@')?;
        let side = side.parse().ok()?;
        let source = self.sources.get(picture)?;
        (source.kind == SourceKind::Photo).then_some((source, side))
    }
}
