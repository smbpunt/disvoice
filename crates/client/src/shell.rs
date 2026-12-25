//! Root of the main window: the backdrop ([`Backdrop`], F157) under everything
//! else, then the application ([`Root`]) and, on top, the images of
//! the watched videos and of the launcher ([`ShareViewer`], F185, F461), painted
//! at the places the call view leaves them ([`VideoPlaces`]). These are sibling entities; the backdrop
//! and `Root` are drawn cached (`AnyView::cached`): a share image
//! only redraws its surface and its layer, never the backdrop, the
//! call view, the chat or the channels.

use std::path::PathBuf;

use disvoice_client_core::app::{AppHandle, DesktopIntent, Intent};
use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, Subscription, Window, div,
};

use crate::backdrop::Backdrop;
use crate::intents::Intents;
use crate::root::Root;
use crate::theme;
use crate::views::VideoPlaces;
use crate::views::video::Videos;
use crate::views::viewer::ShareViewer;

/// Content of the main window.
pub(crate) struct Shell {
    backdrop: AnyView,
    root: Entity<Root>,
    viewer: Entity<ShareViewer>,
    /// The window in the foreground or not, for the engine (F324).
    _activation: Subscription,
}

impl Shell {
    pub(crate) fn new(
        engine: AppHandle,
        log_file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let views = engine.views();
        let sender = engine.sender();
        let videos = Videos {
            feeds: engine.videos(),
            preview: engine.launcher_preview(),
            own: engine.own_videos(),
            intents: Intents::new(engine.sender()),
        };
        let places = VideoPlaces::default();
        let shown = places.clone();
        let viewer = cx.new(|cx| ShareViewer::new(views, videos, shown, window, cx));
        let root = cx.new(|cx| Root::new(engine, log_file, places, window, cx));
        #[cfg(feature = "measure")]
        let backdrop: AnyView = if crate::measure::proto::on() {
            cx.new(|cx| crate::measure::neon::Neon::new(window, cx))
                .into()
        } else {
            cx.new(|cx| Backdrop::new(window, cx)).into()
        };
        #[cfg(not(feature = "measure"))]
        let backdrop: AnyView = cx.new(|cx| Backdrop::new(window, cx)).into();
        let activation = cx.observe_window_activation(window, move |_, window, _| {
            let active = window.is_window_active();
            let _ = sender.send(Intent::Desktop(DesktopIntent::Foreground(active)));
        });
        Self {
            backdrop,
            root,
            viewer,
            _activation: activation,
        }
    }

    #[cfg(feature = "measure")]
    /// The application view, for the measures (T83).
    pub(crate) fn root(&self) -> &Entity<Root> {
        &self.root
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let backdrop = self
            .backdrop
            .clone()
            .cached(StyleRefinement::default().absolute().inset_0().size_full());
        let app = AnyView::from(self.root.clone())
            .cached(StyleRefinement::default().flex_1().h_full().min_w_0());
        // The images come after the root: they read the places the
        // call view just recorded.
        div()
            .relative()
            .size_full()
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(backdrop)
            .child(div().absolute().inset_0().flex().child(app))
            .child(self.viewer.clone())
    }
}
