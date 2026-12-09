//! Partage regardé dans sa fenêtre à part (F154) : fenêtre normale,
//! redimensionnable et déplaçable, avec la vidéo, le volume du partage,
//! « Plein écran », « Ramener » et « Arrêter de regarder ». Le modèle
//! décide où est le partage et où ouvrir la fenêtre ; ici, on l'ouvre, on
//! la remplit, et on rend au modèle sa fermeture par le système et chaque
//! changement de place.

use disvoice_client_core::app::{
    Intent, Screen, ScreenRect, ShareIntent, VideoFeed, ViewerPlace, ViewerView, WindowPlacement,
    viewer_window_placement,
};
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement as _,
    PlatformDisplay, Render, Styled as _, Subscription, Window, WindowBounds, WindowHandle,
    WindowOptions, div, point, px, size,
};

use super::controls::chip;
use super::slider::slider;
use super::video::VideoSurface;
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::{self, Theme};

/// Contenu de la fenêtre du partage.
pub(crate) struct ShareWindow {
    intents: Intents,
    feed: VideoFeed,
    viewer: ViewerView,
    /// Image, absente pendant le plein écran : une seule surface à la fois.
    surface: Option<Entity<VideoSurface>>,
    _bounds: Subscription,
}

impl ShareWindow {
    fn new(
        viewer: ViewerView,
        feed: VideoFeed,
        intents: Intents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Fermeture par le système : le modèle ramène le partage dans la vue
        // d'appel, puis c'est lui qui fait fermer la fenêtre. Une vue
        // publiée entre les deux la trouve donc encore ouverte, et ne la
        // rouvre pas.
        let closing = intents.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing.send(Intent::Share(ShareIntent::BringBack));
            false
        });
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            if let Some(placement) = placement_of(window, cx) {
                this.intents.send(Intent::PlaceViewerWindow(placement));
            }
        });
        let mut this = Self {
            intents,
            feed,
            viewer: viewer.clone(),
            surface: None,
            _bounds: bounds,
        };
        this.set(viewer, window, cx);
        this
    }

    /// Nouvel état du partage regardé : image montrée ici seulement hors
    /// du plein écran ; titre suivant le partage regardé.
    pub(crate) fn set(&mut self, viewer: ViewerView, window: &mut Window, cx: &mut Context<Self>) {
        let shown = (viewer.place == ViewerPlace::Window).then_some(viewer.lang);
        show_video(&mut self.surface, shown, &self.feed, window, cx);
        if viewer.window_title != self.viewer.window_title {
            window.set_window_title(&viewer.window_title);
        }
        self.viewer = viewer;
        cx.notify();
    }
}

/// Montre l'image à un emplacement (`shown` donne alors la langue
/// affichée), ou l'en retire (`None`) : la surface est créée quand l'image
/// arrive et retirée de l'atlas quand elle part. Le flux est celui, unique,
/// du moteur : rien n'est décodé ici.
pub(crate) fn show_video<T>(
    slot: &mut Option<Entity<VideoSurface>>,
    shown: Option<Lang>,
    feed: &VideoFeed,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    match (shown, slot.take()) {
        (Some(lang), Some(surface)) => {
            surface.update(cx, |surface, cx| surface.set_lang(lang, cx));
            *slot = Some(surface);
        }
        (Some(lang), None) => {
            let feed = feed.clone();
            *slot = Some(cx.new(|cx| VideoSurface::new(feed, lang, window, cx)));
        }
        (None, Some(surface)) => surface.update(cx, |surface, _| surface.release(window)),
        (None, None) => {}
    }
}

/// Ouvre la fenêtre du partage à la place que donne le modèle ; `None` si
/// le système la refuse (le modèle ramène alors le partage dans la vue
/// d'appel).
pub(crate) fn open(
    viewer: &ViewerView,
    feed: VideoFeed,
    intents: &Intents,
    cx: &mut App,
) -> Option<WindowHandle<ShareWindow>> {
    let displays = cx.displays();
    let screens: Vec<Screen> = displays
        .iter()
        .filter_map(|display| screen_of(display.as_ref()))
        .collect();
    let primary = cx
        .primary_display()
        .and_then(|display| screen_of(display.as_ref()))
        .or_else(|| screens.first().cloned());
    let placement =
        primary.map(|primary| viewer_window_placement(viewer.window.as_ref(), &primary, &screens));
    let display_id = placement.as_ref().and_then(|placement| {
        displays
            .iter()
            .find(|display| screen_of(display.as_ref()).is_some_and(|s| s.id == placement.screen))
            .map(|display| display.id())
    });
    let options = WindowOptions {
        window_bounds: placement
            .map(|placement| WindowBounds::Windowed(bounds_of(placement.bounds))),
        display_id,
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(viewer.window_title.clone().into()),
            ..gpui::TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };
    let (viewer, intents) = (viewer.clone(), intents.clone());
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| ShareWindow::new(viewer, feed, intents, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::warn!("fenêtre du partage refusée : {error}");
            None
        }
    }
}

/// Ferme la fenêtre du partage.
pub(crate) fn close(handle: WindowHandle<ShareWindow>, cx: &mut App) {
    let closed = handle.update(cx, |share, window, cx| {
        show_video(&mut share.surface, None, &share.feed, window, cx);
        window.remove_window();
    });
    if closed.is_err() {
        tracing::debug!("fenêtre du partage déjà fermée");
    }
}

/// Écran tel que le modèle le connaît ; sans identifiant stable, ignoré.
fn screen_of(display: &dyn PlatformDisplay) -> Option<Screen> {
    let id = display.uuid().ok()?.to_string();
    Some(Screen {
        id,
        bounds: rect_of(display.bounds())?,
    })
}

/// Place actuelle de la fenêtre : son écran, et son rectangle dans la
/// grandeur qu'attend `open_window`, pour que la taille fasse l'aller-retour
/// exact (voir [`opening_bounds`]).
fn placement_of(window: &Window, cx: &App) -> Option<WindowPlacement> {
    let screen = screen_of(window.display(cx)?.as_ref())?;
    Some(WindowPlacement {
        screen: screen.id,
        bounds: rect_of(opening_bounds(window)?)?,
    })
}

/// macOS : `window_bounds()` rend le cadre entier, barre de titre
/// comprise (`NSWindow::frame`), mais `open_window` prend la taille comme
/// celle du contenu (`initWithContentRect`) ; l'origine, elle, est le coin
/// haut gauche du cadre dans les deux sens (`setFrameTopLeftPoint`). On
/// garde donc l'origine du cadre et la taille du contenu. Plein écran du
/// système : rien de gardé.
#[cfg(target_os = "macos")]
fn opening_bounds(window: &Window) -> Option<Bounds<gpui::Pixels>> {
    match window.window_bounds() {
        WindowBounds::Windowed(frame) => Some(Bounds::new(frame.origin, window.viewport_size())),
        WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_) => None,
    }
}

/// Windows (et ailleurs) : `window_bounds()` rend déjà le rectangle du
/// contenu, hors agrandissement, celui que prend `open_window`.
#[cfg(not(target_os = "macos"))]
fn opening_bounds(window: &Window) -> Option<Bounds<gpui::Pixels>> {
    Some(window.window_bounds().get_bounds())
}

/// Conversion d'unité : points GPUI en points entiers.
fn rect_of(bounds: Bounds<gpui::Pixels>) -> Option<ScreenRect> {
    let whole = |value: gpui::Pixels| f32::from(value).round();
    ScreenRect::new(
        whole(bounds.origin.x) as i32,
        whole(bounds.origin.y) as i32,
        whole(bounds.size.width).max(0.) as u32,
        whole(bounds.size.height).max(0.) as u32,
    )
}

fn bounds_of(rect: ScreenRect) -> Bounds<gpui::Pixels> {
    Bounds::new(
        point(px(rect.x() as f32), px(rect.y() as f32)),
        size(px(rect.width() as f32), px(rect.height() as f32)),
    )
}

impl Render for ShareWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let body = match &self.surface {
            Some(surface) => div().flex_1().min_h_0().child(surface.clone()),
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(caption(
                    ViewerLabel::ShownFullscreen.text(self.viewer.lang),
                    &t,
                )),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(t.color.background)
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(body)
            .child(controls(&self.viewer, &self.intents, &t))
    }
}

/// État, volume et commandes du partage, sous l'image.
fn controls(viewer: &ViewerView, intents: &Intents, t: &Theme) -> impl IntoElement {
    let share = |intent| intents.on_click(Intent::Share(intent));
    let lang = viewer.lang;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.xl)
        .border_t(t.size.border)
        .border_color(t.color.divider)
        .bg(t.color.panel)
        .children(viewer.status.clone().map(|text| caption(text, t)))
        .child(slider(&viewer.volume, "window-share-volume", intents, t))
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .child(chip(
                    "window-fullscreen",
                    viewer.fullscreen_button.clone(),
                    false,
                    Some(share(ShareIntent::ToggleFullscreen)),
                    t,
                ))
                .child(chip(
                    "window-bring-back",
                    ViewerLabel::BringBack.text(lang),
                    false,
                    Some(share(ShareIntent::BringBack)),
                    t,
                ))
                .child(chip(
                    "window-stop",
                    ViewerLabel::StopWatchingWindow.text(lang),
                    false,
                    Some(share(ShareIntent::StopWatching)),
                    t,
                )),
        )
}
