//! Racine de la fenêtre principale : l'application ([`Root`]) et, à sa
//! droite, le partage regardé ([`ViewerPanel`]). Ce sont deux entités
//! sœurs et `Root` est dessinée en cache (`AnyView::cached`) : une image du
//! partage ne redessine que le panneau, jamais le chat ni les canaux.

use std::path::PathBuf;

use disvoice_client_core::app::AppHandle;
use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, Window, div,
};

use crate::intents::Intents;
use crate::root::Root;
use crate::views::viewer::ViewerPanel;

/// Contenu de la fenêtre principale.
pub(crate) struct Shell {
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
        Self { root, viewer }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let app = AnyView::from(self.root.clone())
            .cached(StyleRefinement::default().flex_1().h_full().min_w_0());
        div()
            .flex()
            .size_full()
            .child(app)
            .child(self.viewer.clone())
    }
}
