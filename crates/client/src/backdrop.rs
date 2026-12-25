//! Backdrop of the main window (F157, F496, F502), in its own entity, laid
//! under everything else and drawn cached: it only redraws if the
//! theme, the size or the scale factor changes, or at a step of its drift.
//! Such a step does not draw the application again, drawn cached, but GPUI
//! draws the layer of the videos with the shell. The pixels (blobs, vignette and
//! grain tile) are computed by
//! `client-core` from the values of the theme (F493), off the interface
//! thread; here, we stretch and
//! repeat them (approach B of the T43 prototype, guidelines in `docs/v1.4/decisions.md`).
//!
//! - The images of a theme are computed once, and kept while it is one of the
//!   last two applied: going from one's own theme to that of a server and back
//!   computes nothing. Those of the two themes of "System" are computed at
//!   launch and stay: the system goes from one to the other without a flash.
//! - What is no longer kept is given back to the atlas once, by this view
//!   ([`Shelf`]): a second `drop_image` of the same image can free a texture
//!   still in use (Metal). The view redraws in the same turn.
//! - The background image is large: only that of the applied theme is kept.
//! - A theme previewed without being applied (F506) has its own place, for as
//!   long as it is on screen; it takes none if the images of the backdrop are
//!   already its own, so that no image is ever in two places.
//! - The grain tile depends on the scale factor: it is recomputed
//!   when it changes (window moved to another screen), and kept for
//!   each factor already seen. A size change recomputes nothing.
//! - The drift ([`BackdropDrift`], in `client-core`) keeps one timer while the
//!   backdrop moves, and none otherwise (F497).

mod images;
mod paint;
mod previewed;

use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::app::{
    AppView, BackdropDrift, BackdropPicture, BlobShift, DisplayError, Shelf,
};
use gpui::{
    App, Context, IntoElement, ParentElement as _, Render, RenderImage, Styled as _, Subscription,
    Task, Window, canvas, div,
};
use tokio::sync::watch;

use self::images::{Fixtures, Picture, Prepared, tile};
pub(crate) use self::paint::Drawing;
use crate::theme::{self, ActiveTheme, BackdropPaint};

/// Themes whose images are kept, besides those of "System": one's own and that
/// of the last server.
const KEPT_THEMES: usize = 2;
/// Background images kept: that of the applied theme.
const KEPT_PICTURES: usize = 1;

/// Window backdrop.
pub(crate) struct Backdrop {
    /// Screens of the engine, for what holds the backdrop still and for its
    /// image.
    views: watch::Receiver<Arc<AppView>>,
    prepared: Shelf<BackdropPaint, Prepared>,
    pictures: Shelf<BackdropPicture, Picture>,
    /// Images of the theme previewed, those above not being its own.
    previewed: Shelf<BackdropPaint, Prepared>,
    previewed_pictures: Shelf<BackdropPicture, Picture>,
    drift: BackdropDrift<Task<()>>,
    /// Shifts of the blobs last drawn.
    drawn: Vec<BlobShift>,
    /// Scale factor of the window.
    scale: f32,
    _following: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl Backdrop {
    /// Backdrop of the applied theme, those of `ahead` prepared after it.
    pub(crate) fn new(
        views: watch::Receiver<Arc<AppView>>,
        ahead: &[Arc<disvoice_theme::Theme>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = cx.observe_global_in::<ActiveTheme>(window, |this, window, cx| {
            this.show_theme(window, cx);
            this.follow(window, cx);
            cx.notify();
        });
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            this.follow_scale(window.scale_factor(), cx);
        });
        let activation = cx.observe_window_activation(window, Self::follow);
        let following = Self::follow_views(views.clone(), window, cx);
        let mut this = Self {
            views,
            prepared: Shelf::new(KEPT_THEMES),
            pictures: Shelf::new(KEPT_PICTURES),
            previewed: Shelf::new(1),
            previewed_pictures: Shelf::new(1),
            drift: BackdropDrift::default(),
            drawn: Vec::new(),
            scale: window.scale_factor(),
            _following: following,
            _subscriptions: [theme, bounds, activation],
        };
        this.show_theme(window, cx);
        for values in ahead {
            let paint = BackdropPaint::new(values);
            let known = this.prepared.get(&paint).is_some();
            this.prepared.pin(paint.clone(), |_| Prepared::default());
            if !known {
                this.compute(paint, cx);
            }
        }
        this.follow(window, cx);
        this
    }

    fn follow_views(
        mut views: watch::Receiver<Arc<AppView>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while views.changed().await.is_ok() {
                if this.update_in(cx, Self::follow).is_err() {
                    break;
                }
            }
        })
    }

    /// Follows what the engine says and the window: images to show, movement or
    /// not. Nothing is redrawn unless an image changes.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (scene, picture, previewed) = {
            let view = self.views.borrow();
            let scene = view.backdrop_scene(window.is_window_active());
            (
                scene,
                view.backdrop.picture.clone(),
                view.previewed().cloned(),
            )
        };
        self.show_picture(picture, window, cx);
        self.show_previewed(previewed, window, cx);
        let now = cx.background_executor().now();
        self.drift.follow(scene, now, |step| Self::timer(step, cx));
    }

    /// Timer of the drift, cancelled as soon as it is dropped.
    fn timer(step: Duration, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(step).await;
                if this.update(cx, Self::step).is_err() {
                    break;
                }
            }
        })
    }

    /// A step of the drift: the view redraws only if a blob changes pixel.
    fn step(&mut self, cx: &mut Context<Self>) {
        self.drift.step(cx.background_executor().now());
        let shifts = self.shifts(&theme::current(cx).backdrop);
        if shifts != self.drawn {
            cx.notify();
        }
    }

    /// Shifts of the blobs of a theme, now.
    fn shifts(&self, paint: &BackdropPaint) -> Vec<BlobShift> {
        let fixtures = self.prepared.get(paint).and_then(Prepared::fixtures);
        fixtures
            .into_iter()
            .flat_map(|fixtures| &fixtures.blobs)
            .map(|blob| blob.placement.shift(self.drift.moved(), self.scale))
            .collect()
    }

    /// Scale factor of the window, on every change of its bounds:
    /// tiles are computed for a factor never seen yet.
    fn follow_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        let known: Vec<_> = self
            .prepared
            .iter_mut()
            .chain(self.previewed.iter_mut())
            .map(|(paint, _)| paint.clone())
            .collect();
        for paint in known {
            self.compute_tile(paint, cx);
        }
        cx.notify();
    }

    /// Images of the applied theme: computed if they are not kept, those of
    /// the oldest given back.
    fn show_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paint = theme::current(cx).backdrop.clone();
        let known = self.prepared.get(&paint).is_some();
        let left = self.prepared.show(paint.clone(), |_| Prepared::default());
        release(left.into_iter().flat_map(Prepared::into_images), window, cx);
        if !known {
            self.compute(paint, cx);
        }
    }

    /// Computes the images of a theme, off the interface thread. If it is no
    /// longer kept once they are ready, they go without having been drawn.
    fn compute(&mut self, paint: BackdropPaint, cx: &mut Context<Self>) {
        let of = paint.clone();
        compute(
            move || Fixtures::compute(&of),
            {
                let paint = paint.clone();
                move |this, fixtures| {
                    if let Some(prepared) = this.images_mut(&paint) {
                        prepared.set_fixtures(fixtures);
                    }
                }
            },
            cx,
        );
        self.compute_tile(paint, cx);
    }

    /// Grain tile of a theme for the current scale factor, unless
    /// it has no grain, or the tile is already known or on its way.
    fn compute_tile(&mut self, paint: BackdropPaint, cx: &mut Context<Self>) {
        let scale = self.scale;
        let prepared = self.images_mut(&paint);
        if !prepared.is_some_and(|prepared| prepared.wants_tile(paint.grain, scale)) {
            return;
        }
        let of = paint.clone();
        compute(
            move || tile(&of, scale),
            move |this, image| {
                if let Some(prepared) = this.images_mut(&paint) {
                    prepared.set_tile(scale, image);
                }
            },
            cx,
        );
    }

    /// Background image given by the model, already prepared (F502): decoded
    /// off the interface thread, the former given back at once.
    fn show_picture(
        &mut self,
        picture: Option<BackdropPicture>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = match picture {
            Some(picture) => self
                .pictures
                .show(picture, |picture| decode(picture.clone(), window, cx)),
            None => self.pictures.clear(),
        };
        if !left.is_empty() {
            let images = left.iter().filter_map(Picture::image).cloned();
            release(images, window, cx);
            cx.notify();
        }
    }

    /// What there is to draw now.
    fn drawing(&mut self, paint: &BackdropPaint) -> Drawing {
        self.drawn = self.shifts(paint);
        Drawing {
            shifts: self.drawn.clone(),
            ..self.applied(paint, 1.0)
        }
    }

    /// The backdrop of the applied theme for its preview, at this zoom (F494),
    /// blobs at rest. The images stay those of this view: who draws them must
    /// observe it, and draw again each time it does, since it gives back those
    /// it no longer shows.
    pub(crate) fn miniature(&self, zoom: f32, cx: &App) -> Drawing {
        self.applied(&theme::current(cx).backdrop, zoom)
    }

    /// The backdrop of the applied theme with its blobs at rest.
    fn applied(&self, paint: &BackdropPaint, zoom: f32) -> Drawing {
        let picture = self.views.borrow().backdrop.picture.clone();
        self.still(paint, picture.as_ref(), zoom)
    }

    /// A backdrop with its blobs at rest: that of the applied theme, or of the
    /// one previewed (F506), under the conditions of [`Self::miniature`].
    pub(crate) fn still(
        &self,
        paint: &BackdropPaint,
        picture: Option<&BackdropPicture>,
        zoom: f32,
    ) -> Drawing {
        let known = self.prepared.get(paint);
        let known = known.or_else(|| self.previewed.get(paint));
        let picture = picture.and_then(|picture| {
            let kept = self.pictures.get(picture);
            let kept = kept.or_else(|| self.previewed_pictures.get(picture));
            kept?.image().cloned()
        });
        Drawing {
            fixtures: known
                .and_then(Prepared::fixtures)
                .cloned()
                .unwrap_or_default(),
            tile: known.and_then(|known| known.tile(self.scale)),
            shifts: Vec::new(),
            picture: picture.zip(paint.veil),
            paint: paint.clone(),
            scale: self.scale,
            zoom,
        }
    }
}

/// Images that leave the atlas: each comes here once, from the shelf that gave
/// it up, and nothing draws it any more.
fn release(
    images: impl Iterator<Item = Arc<RenderImage>>,
    window: &mut Window,
    cx: &mut Context<Backdrop>,
) {
    for image in images {
        cx.drop_image(image, Some(window));
    }
}

/// Decodes a background image off the interface thread.
fn decode(picture: BackdropPicture, window: &Window, cx: &mut Context<Backdrop>) -> Picture {
    let task = cx.spawn_in(window, async move |this, cx| {
        let source = picture.clone();
        let decoded = cx
            .background_executor()
            .spawn(async move { source.decode() });
        let decoded = decoded.await;
        let shown = this.update(cx, |this, cx| {
            let applied = this.pictures.get_mut(&picture);
            let slot = applied.or_else(|| this.previewed_pictures.get_mut(&picture));
            if let Some(slot) = slot {
                finish(slot, decoded);
                cx.notify();
            }
        });
        if shown.is_err() {
            tracing::debug!("backdrop closed before its image was decoded");
        }
    });
    Picture::Decoding(task)
}

/// The image of `slot` has been decoded, or refused.
fn finish(slot: &mut Picture, decoded: Result<image::Frame, DisplayError>) {
    let ready = match decoded {
        Ok(frame) => Picture::Ready(Arc::new(RenderImage::new([frame]))),
        Err(error) => {
            tracing::warn!("background image not shown: {error}");
            Picture::Refused
        }
    };
    if let Picture::Decoding(task) = std::mem::replace(slot, ready) {
        // The task that brings it: let it end by itself.
        task.detach();
    }
}

/// Runs `work` off the interface thread, then gives its result to the
/// backdrop, which redraws.
fn compute<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    install: impl FnOnce(&mut Backdrop, T) + 'static,
    cx: &mut Context<Backdrop>,
) {
    cx.spawn(async move |this, cx| {
        let computed = cx.background_executor().spawn(async move { work() }).await;
        let installed = this.update(cx, |this, cx| {
            install(this, computed);
            cx.notify();
        });
        if installed.is_err() {
            tracing::debug!("backdrop closed before its images were computed");
        }
    })
    .detach();
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let drawing = self.drawing(&theme.backdrop);
        div()
            .size_full()
            .overflow_hidden()
            .bg(theme.color.background)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| drawing.paint(bounds, window),
                )
                .size_full(),
            )
    }
}
