//! Partage regardé (F120, F123, F154) : panneau à droite de la fenêtre
//! principale (titre, « Sans son » (F122), volume du partage, plein écran,
//! fenêtre à part et « Ne plus regarder », puis l'image). Entité à part de
//! la racine, et l'image dans la sienne : une nouvelle image ne redessine
//! ni ce panneau ni le chat (un réglage, lui, passe par un nouvel écran du
//! moteur et redessine tout, comme le reste de l'interface).
//!
//! Il ouvre et ferme aussi, d'après le modèle, la fenêtre à part
//! ([`super::share_window`]) et la fenêtre plein écran
//! ([`super::viewer_window`]). Une seule chaîne de décodage (celle du
//! moteur) et une seule image affichée à la fois : chaque changement
//! retire d'abord l'image de là où elle n'est plus, puis la montre là où
//! elle va.

use std::sync::Arc;

use disvoice_client_core::app::{AppView, Intent, ShareIntent, VideoFeed, ViewerPlace, ViewerView};
use disvoice_client_core::i18n::ViewerLabel;
use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task,
    Window, WindowHandle, div,
};
use tokio::sync::watch;

use super::controls::{chip, slider};
use super::share_window::{self, ShareWindow, show_video};
use super::video::VideoSurface;
use super::viewer_window::{self, FullscreenViewer};
use super::widgets::{caption, panel};
use crate::intents::Intents;
use crate::theme::{self, Theme};

/// Partage regardé, s'il y en a un.
pub(crate) struct ViewerPanel {
    intents: Intents,
    feed: VideoFeed,
    viewer: Option<ViewerView>,
    /// Image dans ce panneau ; absente ailleurs.
    surface: Option<Entity<VideoSurface>>,
    window: Option<WindowHandle<ShareWindow>>,
    fullscreen: Option<WindowHandle<FullscreenViewer>>,
    _views: Task<()>,
}

impl ViewerPanel {
    /// Suit les écrans du moteur pour n'en garder que le partage regardé.
    pub(crate) fn new(
        mut views: watch::Receiver<Arc<AppView>>,
        feed: VideoFeed,
        intents: Intents,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let viewer = views.borrow_and_update().share.viewer.clone();
                let updated = this.update_in(cx, |this, window, cx| this.set(viewer, window, cx));
                if updated.is_err() || views.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            intents,
            feed,
            viewer: None,
            surface: None,
            window: None,
            fullscreen: None,
            _views: task,
        }
    }

    /// Nouvel état du partage regardé ; rien à faire s'il n'a pas changé.
    /// Retire l'image de là où elle n'est plus avant de la montrer ailleurs.
    fn set(&mut self, viewer: Option<ViewerView>, window: &mut Window, cx: &mut Context<Self>) {
        if viewer == self.viewer {
            return;
        }
        let place = viewer.as_ref().map(|viewer| viewer.place);
        let fullscreen = viewer.as_ref().filter(|viewer| viewer.place.fullscreen());
        if fullscreen.is_none()
            && let Some(handle) = self.fullscreen.take()
        {
            viewer_window::close(handle, cx);
        }
        let in_panel = place == Some(ViewerPlace::Panel);
        if !in_panel {
            show_video(&mut self.surface, None, &self.feed, window, cx);
        }
        self.follow_window(viewer.as_ref(), cx);
        if in_panel {
            let lang = viewer.as_ref().map(|viewer| viewer.lang);
            show_video(&mut self.surface, lang, &self.feed, window, cx);
        }
        match (fullscreen, self.fullscreen) {
            (Some(viewer), Some(handle)) => {
                viewer_window::follow_lang(handle, &viewer.title, viewer.lang, cx);
            }
            (Some(viewer), None) => self.open_fullscreen(viewer, cx),
            (None, _) => {}
        }
        self.viewer = viewer;
        cx.notify();
    }

    /// Ouvre, met à jour ou ferme la fenêtre à part (F154).
    fn follow_window(&mut self, viewer: Option<&ViewerView>, cx: &mut Context<Self>) {
        let wanted = viewer.filter(|viewer| viewer.place.window_open());
        match (wanted, self.window.take()) {
            (Some(viewer), Some(handle)) => {
                let updated = handle.update(cx, |share, window, cx| {
                    share.set(viewer.clone(), window, cx);
                });
                // Fenêtre disparue sans passer par le modèle : il ramène le
                // partage au panneau, comme pour une fermeture par le système.
                match updated {
                    Ok(()) => self.window = Some(handle),
                    Err(_) => self.intents.send(Intent::Share(ShareIntent::BringBack)),
                }
            }
            (Some(viewer), None) => {
                self.window = share_window::open(viewer, self.feed.clone(), &self.intents, cx);
                // Fenêtre refusée : le modèle ramène le partage au panneau.
                if self.window.is_none() {
                    self.intents.send(Intent::Share(ShareIntent::BringBack));
                }
            }
            (None, Some(handle)) => share_window::close(handle, cx),
            (None, None) => {}
        }
    }

    /// Ouvre la fenêtre plein écran, sur l'écran de la fenêtre à part si
    /// elle est ouverte, sinon sur l'écran principal.
    fn open_fullscreen(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        let display = self.window.and_then(|handle| {
            handle
                .update(cx, |_, window, cx| {
                    window.display(cx).map(|display| display.id())
                })
                .ok()
                .flatten()
        });
        let feed = self.feed.clone();
        self.fullscreen =
            viewer_window::open(&viewer.title, viewer.lang, feed, &self.intents, display, cx);
        // Fenêtre refusée : le modèle revient d'où il venait.
        if self.fullscreen.is_none() {
            self.intents
                .send(Intent::Share(ShareIntent::ExitFullscreen));
        }
    }
}

impl Render for ViewerPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        // Rien de regardé, ou regardé dans sa fenêtre à part : pas de
        // panneau, le chat et les canaux reprennent la place (F154).
        let Some(viewer) = self
            .viewer
            .as_ref()
            .filter(|viewer| !viewer.place.window_open())
        else {
            return div();
        };
        let body = match &self.surface {
            Some(surface) => div().flex_1().min_h_0().child(surface.clone()),
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(caption(ViewerLabel::ShownFullscreen.text(viewer.lang), &t)),
        };
        panel(&t)
            .flex()
            .flex_col()
            .w(t.size.viewer_column)
            .flex_shrink_0()
            .my(t.space.md)
            .mr(t.space.md)
            .overflow_hidden()
            .child(header(viewer, &self.intents, &t))
            .child(body.bg(t.color.video))
    }
}

/// Titre, état et commandes du partage regardé.
fn header(viewer: &ViewerView, intents: &Intents, t: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.xl)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t.space.md)
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.semibold)
                        .truncate()
                        .child(SharedString::from(viewer.title.clone())),
                )
                .child(commands(viewer, intents, t)),
        )
        .children(viewer.status.clone().map(|text| caption(text, t)))
        .child(slider(&viewer.volume, "share-volume", intents, t))
}

/// Plein écran, fenêtre à part et « Ne plus regarder ».
fn commands(viewer: &ViewerView, intents: &Intents, t: &Theme) -> impl IntoElement {
    let share = |intent| intents.on_click(Intent::Share(intent));
    div()
        .flex()
        .gap(t.space.xs)
        .child(chip(
            "viewer-fullscreen",
            viewer.fullscreen_button.clone(),
            false,
            Some(share(ShareIntent::ToggleFullscreen)),
            t,
        ))
        .child(chip(
            "viewer-window",
            ViewerLabel::OpenInWindow.text(viewer.lang),
            false,
            // Inactif en plein écran (F154).
            viewer.window_button.then(|| share(ShareIntent::OpenWindow)),
            t,
        ))
        .child(chip(
            "viewer-stop",
            ViewerLabel::StopWatching.text(viewer.lang),
            false,
            Some(share(ShareIntent::StopWatching)),
            t,
        ))
}
