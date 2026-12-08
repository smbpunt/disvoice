//! Image d'un partage regardé (T18, T31), dans son entité GPUI à elle :
//! une nouvelle image ne redessine qu'elle, ni le chat ni la liste des
//! canaux. Seule la dernière image compte : le flux du moteur
//! (`tokio::sync::watch`) écrase celles que l'affichage n'a pas prises.
//!
//! macOS : l'image NV12 part telle quelle vers Metal (`gpui::surface`).
//! Ailleurs, ou avec `DISVOICE_VIDEO_IMAGE=1` sous macOS : conversion en
//! BGRA hors du fil de l'interface, puis `RenderImage` ; l'image précédente
//! est retirée de l'atlas à chaque nouvelle (`drop_image`), sans quoi la
//! mémoire grossirait à chaque image.

use std::sync::Arc;

use disvoice_client_core::app::VideoFeed;
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use disvoice_client_core::media::VideoFrame;
use gpui::{
    AnyElement, AppContext as _, Context, IntoElement, ObjectFit, ParentElement as _, Render,
    RenderImage, Styled as _, StyledImage as _, Task, Window, div, img,
};
use image::{Frame, RgbaImage};

use super::widgets::caption;
use crate::theme;

/// Variable d'environnement qui force l'affichage par image sous macOS.
const FORCE_IMAGE: &str = "DISVOICE_VIDEO_IMAGE";

/// Image prête à dessiner.
enum Picture {
    /// Tampon NV12 dessiné par Metal.
    #[cfg(target_os = "macos")]
    Surface(disvoice_platform::share::CVPixelBuffer),
    /// Image BGRA dans l'atlas de la fenêtre.
    Image(Arc<RenderImage>),
}

/// Dernière image d'un partage regardé.
pub(crate) struct VideoSurface {
    picture: Option<Picture>,
    /// Langue de l'attente de la première image (F187).
    lang: Lang,
    _feed: Task<()>,
}

impl VideoSurface {
    /// Suit le flux d'images du moteur dans cette fenêtre.
    pub(crate) fn new(
        feed: VideoFeed,
        lang: Lang,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let as_image = !cfg!(target_os = "macos") || std::env::var_os(FORCE_IMAGE).is_some();
        let task = cx.spawn_in(window, async move |this, cx| {
            let mut feed = feed;
            loop {
                let frame = feed.borrow_and_update().clone();
                let picture = match frame {
                    Some(frame) if as_image => {
                        let converted = cx.background_spawn(async move { to_image(&frame) });
                        Some(Prepared::Image(converted.await))
                    }
                    Some(frame) => Some(Prepared::Frame(frame)),
                    None => None,
                };
                let shown = this.update_in(cx, |this, window, cx| this.show(picture, window, cx));
                if shown.is_err() || feed.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            picture: None,
            lang,
            _feed: task,
        }
    }

    /// Langue affichée, suivie quand elle change.
    pub(crate) fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        if lang != self.lang {
            self.lang = lang;
            cx.notify();
        }
    }

    /// Remplace l'image affichée ; l'ancienne quitte l'atlas.
    fn show(&mut self, prepared: Option<Prepared>, window: &mut Window, cx: &mut Context<Self>) {
        let next = prepared.and_then(|prepared| match prepared {
            Prepared::Image(image) => Some(Picture::Image(image)),
            Prepared::Frame(frame) => surface_of(&frame),
        });
        self.replace(next, window);
        cx.notify();
    }

    /// Retire l'image de l'atlas avant que l'entité ne disparaisse.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.replace(None, window);
    }

    fn replace(&mut self, next: Option<Picture>, window: &mut Window) {
        if let Some(Picture::Image(old)) = std::mem::replace(&mut self.picture, next)
            && let Err(error) = window.drop_image(old)
        {
            tracing::debug!("image du partage déjà retirée : {error}");
        }
    }
}

/// Image préparée hors du fil de l'interface, ou image brute à copier dans
/// un tampon (macOS : le tampon ne quitte pas le fil de l'interface).
enum Prepared {
    Image(Arc<RenderImage>),
    Frame(Arc<VideoFrame>),
}

/// Conversion en BGRA, l'ordre des octets qu'attend `RenderImage`.
fn to_image(frame: &VideoFrame) -> Arc<RenderImage> {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    let size = frame.size();
    let image = RgbaImage::from_raw(size.width(), size.height(), bgra)
        .unwrap_or_else(|| RgbaImage::new(size.width(), size.height()));
    Arc::new(RenderImage::new([Frame::new(image)]))
}

#[cfg(target_os = "macos")]
fn surface_of(frame: &VideoFrame) -> Option<Picture> {
    match disvoice_platform::share::video_surface(frame) {
        Ok(buffer) => Some(Picture::Surface(buffer)),
        Err(error) => {
            tracing::warn!("image du partage non affichée : {error}");
            None
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn surface_of(frame: &VideoFrame) -> Option<Picture> {
    Some(Picture::Image(to_image(frame)))
}

impl Render for VideoSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let content: AnyElement = match &self.picture {
            #[cfg(target_os = "macos")]
            Some(Picture::Surface(buffer)) => gpui::surface(buffer.clone())
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            Some(Picture::Image(image)) => img(Arc::clone(image))
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            None => caption(ViewerLabel::WaitingForImage.text(self.lang), &t)
                .text_color(t.color.on_video)
                .into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .bg(t.color.video)
            .child(content)
    }
}
