//! Partage regardé en plein écran (F120), dans sa propre fenêtre : la
//! fenêtre principale garde chat et canaux, sans les redessiner. Échap, ou
//! la fermeture de la fenêtre par le système, rend la main au panneau.

use disvoice_client_core::app::{Intent, ShareIntent, VideoFeed};
use gpui::{
    App, AppContext as _, Bounds, Context, DisplayId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowHandle,
    WindowOptions, div, px, size,
};

use super::video::VideoSurface;
use super::widgets::caption;
use crate::intents::Intents;
use crate::keys::Cancel;

/// Contenu de la fenêtre plein écran.
pub(crate) struct FullscreenViewer {
    surface: Entity<VideoSurface>,
    intents: Intents,
    focus: FocusHandle,
}

impl FullscreenViewer {
    fn new(feed: VideoFeed, intents: Intents, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let surface = cx.new(|cx| VideoSurface::new(feed, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus);
        let closing = intents.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing.send(exit());
            true
        });
        Self {
            surface,
            intents,
            focus,
        }
    }
}

fn exit() -> Intent {
    Intent::Share(ShareIntent::ExitFullscreen)
}

/// Ouvre la fenêtre plein écran sur l'écran donné (celui de la fenêtre du
/// partage, F154), sinon sur l'écran principal ; `None` si le système la
/// refuse (le panneau reste alors sans image, journalisé).
pub(crate) fn open(
    title: &str,
    feed: VideoFeed,
    intents: &Intents,
    display: Option<DisplayId>,
    cx: &mut App,
) -> Option<WindowHandle<FullscreenViewer>> {
    let screen = display
        .and_then(|id| cx.find_display(id))
        .or_else(|| cx.primary_display());
    let bounds = screen
        .as_ref()
        .map(|screen| screen.bounds())
        .unwrap_or_else(|| Bounds::centered(None, size(px(1280.), px(720.)), cx));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Fullscreen(bounds)),
        display_id: screen.map(|screen| screen.id()),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..gpui::TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };
    let intents = intents.clone();
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| FullscreenViewer::new(feed, intents, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::warn!("fenêtre plein écran refusée : {error}");
            None
        }
    }
}

/// Ferme la fenêtre plein écran ; déjà fermée par l'utilisateur : rien.
pub(crate) fn close(handle: WindowHandle<FullscreenViewer>, cx: &mut App) {
    let closed = handle.update(cx, |viewer, window, cx| {
        viewer
            .surface
            .update(cx, |surface, _| surface.release(window));
        window.remove_window();
    });
    if closed.is_err() {
        tracing::debug!("fenêtre plein écran déjà fermée");
    }
}

impl Render for FullscreenViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("fullscreen-viewer")
            .track_focus(&self.focus)
            .on_action(cx.listener(|viewer, _: &Cancel, _, _| viewer.intents.send(exit())))
            .relative()
            .size_full()
            .child(self.surface.clone())
            .child(
                div()
                    .absolute()
                    .top(px(8.))
                    .left(px(12.))
                    .child(caption("Échap : quitter le plein écran")),
            )
    }
}
