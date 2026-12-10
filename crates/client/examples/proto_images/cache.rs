//! Image caches under test.
//!
//! - `GpuiProbe`: GPUI's own `RetainAllImageCache`, wrapped only to record
//!   which images it served ready in which frame (missing-thumbnail check).
//!   It keeps every image until the cache entity is released.
//! - `OwnCache` (fallback 1): decodes the bytes itself off the interface
//!   thread into a `RenderImage`, and drops from the atlas every image that
//!   was not requested during the previous frame. With a virtualised `list`
//!   whose overdraw is one screen, that keeps the visible images and their
//!   neighbours. Images are removed from the atlas once each (a second
//!   `drop_image` of the same image can free a texture still in use), and
//!   only during a draw or after a release, never between a draw and its
//!   presentation.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Entity, ImageCache, ImageCacheError, RenderImage, Resource,
    RetainAllImageCache, Task, WeakEntity, Window, hash,
};

use crate::assets;

/// Frame counter (bumped by the view that owns the cache, in `render`) and
/// the images served ready, by path, with the frame that last served them.
#[derive(Default)]
pub struct Served {
    pub frame: Cell<u64>,
    pub ready: RefCell<HashMap<String, u64>>,
}

impl Served {
    fn mark(&self, resource: &Resource) {
        if let Resource::Path(p) = resource {
            self.ready
                .borrow_mut()
                .insert(p.to_string_lossy().into_owned(), self.frame.get());
        }
    }
}

pub struct GpuiProbe {
    pub inner: Entity<RetainAllImageCache>,
    served: Rc<Served>,
}

impl GpuiProbe {
    pub fn new(served: Rc<Served>, cx: &mut App) -> Entity<Self> {
        let inner = RetainAllImageCache::new(cx);
        cx.new(|_| Self { inner, served })
    }
}

impl ImageCache for GpuiProbe {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let out = self.inner.update(cx, |c, cx| c.load(resource, window, cx));
        if matches!(out, Some(Ok(_))) {
            self.served.mark(resource);
        }
        out
    }
}

enum Slot {
    Loading(Task<()>),
    Ready(Result<Arc<RenderImage>, ImageCacheError>),
}

struct Entry {
    slot: Slot,
    used: u64,
}

pub struct OwnCache {
    this: WeakEntity<OwnCache>,
    entries: HashMap<u64, Entry>,
    served: Rc<Served>,
    evicted_at: u64,
    pub evictions: u64,
    pub max_entries: usize,
    relief: bool,
    last_relief: std::time::Instant,
}

impl OwnCache {
    pub fn new(served: Rc<Served>, relief: bool, cx: &mut App) -> Entity<Self> {
        let entity = cx.new(|cx| Self {
            relief,
            max_entries: 0,
            last_relief: std::time::Instant::now(),
            this: cx.weak_entity(),
            entries: HashMap::new(),
            served,
            evicted_at: 0,
            evictions: 0,
        });
        cx.observe_release(&entity, |cache, cx| {
            for (_, entry) in cache.entries.drain() {
                if let Slot::Ready(Ok(image)) = entry.slot {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        entity
    }

    /// Entries not requested in `frame`: one more frame is needed to sweep
    /// them.
    pub fn has_stale(&self, frame: u64) -> bool {
        self.entries.values().any(|e| e.used < frame)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Once per frame: drop what the previous frame did not request.
    /// Called by the owning view at the start of each of its renders
    /// (frame number already bumped): drops what the previous frame did not
    /// request. Done there, not in `load`, so that images go even when no
    /// image at all is requested any more (all scrolled out).
    pub fn sweep(&mut self, window: &mut Window, cx: &mut App) {
        let frame = self.served.frame.get();
        if self.evicted_at == frame {
            return;
        }
        self.evicted_at = frame;
        let keep_from = frame.saturating_sub(1);
        let stale: Vec<u64> = self
            .entries
            .iter()
            .filter(|(_, e)| e.used < keep_from)
            .map(|(k, _)| *k)
            .collect();
        let any = !stale.is_empty();
        for key in stale {
            if let Some(entry) = self.entries.remove(&key) {
                self.evictions += 1;
                if let Slot::Ready(Ok(image)) = entry.slot {
                    cx.drop_image(image, Some(window));
                }
            }
        }
        // Freed decode buffers stay in malloc's free lists (counted in the
        // footprint) until malloc is asked to give them back.
        if any && self.relief && self.last_relief.elapsed() > std::time::Duration::from_millis(250)
        {
            crate::mem::relief();
            self.last_relief = std::time::Instant::now();
        }
    }
}

impl ImageCache for OwnCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let Resource::Path(path) = resource else {
            return Some(Err(anyhow::anyhow!("only paths in this prototype").into()));
        };
        let key = hash(resource);
        let frame = self.served.frame.get();
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.used = frame;
            return match &entry.slot {
                Slot::Ready(result) => {
                    if result.is_ok() {
                        self.served.mark(resource);
                    }
                    Some(result.clone())
                }
                Slot::Loading(_) => None,
            };
        }
        let path = path.clone();
        let decode = cx
            .background_executor()
            .spawn(async move { decode_file(&path) });
        let weak = self.this.clone();
        let view = window.current_view();
        let task = window.spawn(cx, async move |cx| {
            let result = decode.await.map_err(ImageCacheError::from);
            let _ = cx.update(|_, cx| {
                let _ = weak.update(cx, |cache, _| {
                    if let Some(entry) = cache.entries.get_mut(&key)
                        && let Slot::Loading(task) =
                            std::mem::replace(&mut entry.slot, Slot::Ready(result))
                    {
                        task.detach();
                    }
                });
                cx.notify(view);
            });
        });
        self.entries.insert(
            key,
            Entry {
                slot: Slot::Loading(task),
                used: frame,
            },
        );
        self.max_entries = self.max_entries.max(self.entries.len());
        None
    }
}

/// Frame-driven helper for the owning view.
pub fn request_sweep_frame(cache: &Entity<OwnCache>, frame: u64, window: &mut Window, cx: &App) {
    if cache.read(cx).has_stale(frame) {
        window.request_animation_frame();
    }
}

/// Bytes on hand → `RenderImage`, as the real client would do with what
/// its HTTP client fetched. A GIF is decoded whole (as GPUI does).
pub fn decode_file(path: &Path) -> anyhow::Result<Arc<RenderImage>> {
    let bytes = std::fs::read(path)?;
    decode_bytes(&bytes)
}

pub fn decode_bytes(bytes: &[u8]) -> anyhow::Result<Arc<RenderImage>> {
    if matches!(image::guess_format(bytes)?, image::ImageFormat::Gif) {
        let frames = assets::decode_gif_all(bytes)?;
        return Ok(Arc::new(RenderImage::new(frames)));
    }
    let data = assets::decode_still(bytes)?;
    Ok(Arc::new(RenderImage::new([image::Frame::new(data)])))
}
