//! Partage regardé en plein écran (F120), dans sa propre fenêtre : la
//! fenêtre principale garde chat et canaux, sans les redessiner. Échap, ou
//! la fermeture de la fenêtre par le système, rend la main à la vue d'appel
//! ou à la fenêtre du partage.

use disvoice_client_core::app::{Intent, ShareIntent, VideoFeed};
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use gpui::{
    App, AppContext as _, Bounds, Context, DisplayId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowHandle,
    WindowOptions, div, px, size,
};

use super::video::VideoSurface;
use super::widgets::caption;
use crate::intents::Intents;
use crate::keys::Cancel;
use crate::theme;

/// Taille de la fenêtre quand le système ne donne aucun écran.
const FALLBACK_SIZE: (f32, f32) = (1280., 720.);

/// Contenu de la fenêtre plein écran.
pub(crate) struct FullscreenViewer {
    surface: Entity<VideoSurface>,
    intents: Intents,
    focus: FocusHandle,
    /// Langue affichée, suivie dès qu'elle change (F186).
    lang: Lang,
}

impl FullscreenViewer {
    /// Langue affichée : textes de la fenêtre, titre et attente de l'image.
    fn set_lang(&mut self, title: &str, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        if lang != self.lang {
            self.lang = lang;
            window.set_window_title(title);
            self.surface
                .update(cx, |surface, cx| surface.set_lang(lang, cx));
            cx.notify();
        }
    }
}

impl FullscreenViewer {
    fn new(
        feed: VideoFeed,
        lang: Lang,
        intents: Intents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let surface = cx.new(|cx| VideoSurface::new(feed, lang, window, cx));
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
            lang,
        }
    }
}

fn exit() -> Intent {
    Intent::Share(ShareIntent::ExitFullscreen)
}

/// Ouvre la fenêtre plein écran sur l'écran donné (celui de la fenêtre du
/// partage, F154), sinon sur l'écran principal ; `None` si le système la
/// refuse (journalisé ; le modèle revient alors d'où il venait).
pub(crate) fn open(
    title: &str,
    lang: Lang,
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
        .unwrap_or_else(|| {
            Bounds::centered(None, size(px(FALLBACK_SIZE.0), px(FALLBACK_SIZE.1)), cx)
        });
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
        cx.new(|cx| FullscreenViewer::new(feed, lang, intents, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::warn!("fenêtre plein écran refusée : {error}");
            None
        }
    }
}

/// Fait suivre la langue affichée à la fenêtre plein écran ouverte ;
/// déjà fermée par l'utilisateur : rien.
pub(crate) fn follow_lang(
    handle: WindowHandle<FullscreenViewer>,
    title: &str,
    lang: Lang,
    cx: &mut App,
) {
    let updated = handle.update(cx, |viewer, window, cx| {
        viewer.set_lang(title, lang, window, cx);
    });
    if updated.is_err() {
        tracing::debug!("fenêtre plein écran déjà fermée");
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
        let t = theme::current(cx);
        div()
            .id("fullscreen-viewer")
            .track_focus(&self.focus)
            .on_action(cx.listener(|viewer, _: &Cancel, _, _| viewer.intents.send(exit())))
            .relative()
            .size_full()
            .font_family(t.font.ui)
            .text_size(t.text.md)
            .child(self.surface.clone())
            .child(
                div().absolute().top(t.space.md).left(t.space.xl).child(
                    caption(ViewerLabel::EscapeFullscreen.text(self.lang), &t)
                        .text_color(t.color.on_video),
                ),
            )
    }
}
