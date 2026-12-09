//! Racine de la fenêtre principale : le fond ([`Backdrop`], F157) sous tout
//! le reste, puis l'application ([`Root`]) et, par-dessus, l'image du
//! partage regardé ([`ShareViewer`], F185), peinte à la place que la vue
//! d'appel lui laisse ([`VideoSlot`]). Ce sont des entités sœurs ; le fond
//! et `Root` sont dessinés en cache (`AnyView::cached`) : une image du
//! partage ne redessine que sa surface et son calque, jamais le fond, la
//! vue d'appel, le chat ni les salons.

use std::path::PathBuf;

use disvoice_client_core::app::AppHandle;
use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, Window, div,
};

use crate::backdrop::Backdrop;
use crate::intents::Intents;
use crate::root::Root;
use crate::theme;
use crate::views::viewer::{ShareViewer, VideoSlot};

/// Contenu de la fenêtre principale.
pub(crate) struct Shell {
    backdrop: Entity<Backdrop>,
    root: Entity<Root>,
    viewer: Entity<ShareViewer>,
}

impl Shell {
    pub(crate) fn new(
        engine: AppHandle,
        log_file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let views = engine.views();
        let feed = engine.video();
        let intents = Intents::new(engine.sender());
        let slot = VideoSlot::default();
        let shown = slot.clone();
        let viewer = cx.new(|cx| ShareViewer::new(views, feed, intents, shown, window, cx));
        let root = cx.new(|cx| Root::new(engine, log_file, slot, window, cx));
        let backdrop = cx.new(|cx| Backdrop::new(window, cx));
        Self {
            backdrop,
            root,
            viewer,
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let backdrop = AnyView::from(self.backdrop.clone())
            .cached(StyleRefinement::default().absolute().inset_0().size_full());
        let app = AnyView::from(self.root.clone())
            .cached(StyleRefinement::default().flex_1().h_full().min_w_0());
        // L'image vient après la racine : elle lit la place que la vue
        // d'appel vient de relever.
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
