//! Racine de la fenêtre principale : le fond ([`Backdrop`], F157) sous tout
//! le reste, puis l'application ([`Root`]) et, à sa droite, le partage
//! regardé ([`ViewerPanel`]). Ce sont des entités sœurs ; le fond et `Root`
//! sont dessinés en cache (`AnyView::cached`) : une image du partage ne
//! redessine que le panneau, jamais le fond, le chat ni les canaux.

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
use crate::views::viewer::ViewerPanel;

/// Contenu de la fenêtre principale.
pub(crate) struct Shell {
    backdrop: Entity<Backdrop>,
    root: Entity<Root>,
    viewer: Entity<ViewerPanel>,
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
        let viewer = cx.new(|cx| ViewerPanel::new(views, feed, intents, window, cx));
        let root = cx.new(|cx| Root::new(engine, log_file, window, cx));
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
        div()
            .relative()
            .size_full()
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(backdrop)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .child(app)
                    .child(self.viewer.clone()),
            )
    }
}
