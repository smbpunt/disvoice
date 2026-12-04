//! Panneau du partage regardé (F120, F123), à droite de la fenêtre : titre,
//! « Sans son » (F122), volume du partage, plein écran et « Ne plus
//! regarder », puis l'image. Entité à part de la racine, et l'image dans
//! la sienne : une nouvelle image ne redessine ni ce panneau ni le chat
//! (un réglage, lui, passe par un nouvel écran du moteur et redessine
//! tout, comme le reste de l'interface). Il ouvre et ferme aussi la
//! fenêtre plein écran ([`super::viewer_window`]).

use std::sync::Arc;

use disvoice_client_core::app::{AppView, Intent, ShareIntent, VideoFeed, ViewerView};
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Task, Window, WindowHandle, div, px, rgb,
};
use tokio::sync::watch;

use super::controls::{chip, slider};
use super::video::VideoSurface;
use super::viewer_window::{self, FullscreenViewer};
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme;

/// Partage regardé, s'il y en a un.
pub(crate) struct ViewerPanel {
    intents: Intents,
    feed: VideoFeed,
    viewer: Option<ViewerView>,
    /// Image dans ce panneau ; absente en plein écran.
    surface: Option<Entity<VideoSurface>>,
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
            fullscreen: None,
            _views: task,
        }
    }

    /// Nouvel état du partage regardé ; rien à faire s'il n'a pas changé.
    fn set(&mut self, viewer: Option<ViewerView>, window: &mut Window, cx: &mut Context<Self>) {
        if viewer == self.viewer {
            return;
        }
        let fullscreen = viewer.as_ref().is_some_and(|viewer| viewer.fullscreen);
        let inline = viewer.is_some() && !fullscreen;
        match (inline, self.surface.take()) {
            (true, Some(surface)) => self.surface = Some(surface),
            (true, None) => {
                let feed = self.feed.clone();
                self.surface = Some(cx.new(|cx| VideoSurface::new(feed, window, cx)));
            }
            (false, Some(surface)) => surface.update(cx, |surface, _| surface.release(window)),
            (false, None) => {}
        }
        self.follow_fullscreen(viewer.as_ref(), cx);
        self.viewer = viewer;
        cx.notify();
    }

    /// Ouvre ou ferme la fenêtre plein écran.
    fn follow_fullscreen(&mut self, viewer: Option<&ViewerView>, cx: &mut Context<Self>) {
        let wanted = viewer.filter(|viewer| viewer.fullscreen);
        match (wanted, self.fullscreen.take()) {
            (Some(_), Some(handle)) => self.fullscreen = Some(handle),
            (Some(viewer), None) => {
                self.fullscreen =
                    viewer_window::open(&viewer.title, self.feed.clone(), &self.intents, cx);
                // Fenêtre refusée : le modèle revient au panneau.
                if self.fullscreen.is_none() {
                    self.intents
                        .send(Intent::Share(ShareIntent::ExitFullscreen));
                }
            }
            (None, Some(handle)) => viewer_window::close(handle, cx),
            (None, None) => {}
        }
    }
}

impl Render for ViewerPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Some(viewer) = &self.viewer else {
            return div();
        };
        let body = match &self.surface {
            Some(surface) => div().flex_1().min_h_0().child(surface.clone()),
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(caption("Affiché en plein écran")),
        };
        div()
            .flex()
            .flex_col()
            .w(px(520.))
            .h_full()
            .flex_shrink_0()
            .border_l_1()
            .border_color(rgb(theme::SERVERS_BG))
            .bg(rgb(theme::CHANNELS_BG))
            .child(header(viewer, &self.intents))
            .child(body)
    }
}

/// Titre, état et commandes du partage regardé.
fn header(viewer: &ViewerView, intents: &Intents) -> impl IntoElement {
    let share = |intent| intents.on_click(Intent::Share(intent));
    let fullscreen_label = if viewer.fullscreen {
        "Quitter le plein écran"
    } else {
        "Plein écran"
    };
    let status = viewer
        .waiting
        .then_some("Demande de l'image…")
        .map(str::to_owned)
        .or_else(|| viewer.silent.clone());
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .truncate()
                        .child(SharedString::from(viewer.title.clone())),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(chip(
                            "viewer-fullscreen",
                            fullscreen_label,
                            false,
                            Some(share(ShareIntent::ToggleFullscreen)),
                        ))
                        .child(chip(
                            "viewer-stop",
                            "Ne plus regarder",
                            false,
                            Some(share(ShareIntent::StopWatching)),
                        )),
                ),
        )
        .children(status.map(caption))
        .child(slider(&viewer.volume, "share-volume", intents))
}
