//! The "Theme" tab really laid out by GPUI, in a window that is never on screen
//! (F569). The font of the tests is wider than the one of the application.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{
    AdminTab, AdminThemeView, AppView, ArmTarget, ChannelId, ConfirmView, EditTarget, GifId,
    ThemePreviewView,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px, size,
};
use tokio::sync::mpsc::unbounded_channel;
use tokio::sync::watch;

use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::theme;
use crate::views::attachments::{NearPictures, PictureCache};
use crate::views::select::OpenList;
use crate::views::{Ctx, admin, admin_theme};

/// The page on this tab, the column of its tabs left empty.
struct Page {
    view: AdminThemeView,
    intents: Intents,
    chat_list: ChatList,
    open_list: OpenList,
    pictures: Entity<PictureCache>,
    backdrop: Entity<Backdrop>,
    near: NearPictures,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        self.open_list.window.set(window.viewport_size());
        let ctx = Ctx {
            theme: &t,
            lang: Lang::Fr,
            intents: &self.intents,
            inputs: &[],
            chat_list: &self.chat_list,
            log_file: &PathBuf::new(),
            video_places: &Default::default(),
            player_place: &Default::default(),
            title_zones: &Default::default(),
            open_list: &self.open_list,
            pictures: &self.pictures,
            near: &self.near,
            thumbnails: &Default::default(),
            queue_scroll: &Default::default(),
            list_moves: &Default::default(),
            role_moves: &Default::default(),
            backdrop: &self.backdrop,
        };
        let nav = div().flex_none().w(t.size.settings_column).h_full();
        let tab = admin_theme::theme_tab(&self.view, &ctx, cx);
        let centre = admin::framed(&t).child(admin::scrolled(AdminTab::Theme, tab, &t).size_full());
        div()
            .size_full()
            .text_size(t.text.md)
            .child(admin::columns(nav, centre, None, &t))
    }
}

/// The tab with its preview, the trash of the theme at rest or armed.
fn view((current, named): (&str, bool), armed: bool) -> AdminThemeView {
    let group = EditTarget::for_interface_tests(ChannelId::new(5).unwrap());
    let EditTarget::Group(server, _) = group else {
        panic!("{group:?}");
    };
    AdminThemeView {
        server,
        current: current.into(),
        named,
        preview: Some(ThemePreviewView {
            title: "Aperçu".into(),
            theme: Arc::new(BuiltIn::Dark.theme().unwrap()),
            picture: None,
        }),
        notice: None,
        choose: "Remplacer le thème".into(),
        choosable: true,
        remove: Some(ConfirmView {
            target: ArmTarget::Gif(server, GifId::new("g1").unwrap()),
            armed,
            label: String::new(),
            question: "Supprimer ?".into(),
            hint: String::new(),
        }),
    }
}

/// Where the trash is, in a window of the least width.
fn page(cx: &TestAppContext, view: AdminThemeView) -> VisualTestContext {
    let mut cx = cx.clone();
    cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
    let intents = Intents::new(unbounded_channel().0);
    let screen = Arc::new(AppView::for_interface_tests().expect("a theme"));
    let (_, cx) = cx.add_window_view(|window, cx| Page {
        view,
        chat_list: ChatList::new(intents.clone()),
        open_list: OpenList::new(cx.focus_handle()),
        pictures: PictureCache::new(cx.entity_id(), cx),
        backdrop: cx.new(|cx| Backdrop::new(watch::channel(screen).1, &[], window, cx)),
        near: NearPictures::default(),
        intents,
    });
    cx.simulate_resize(size(px(860.), px(600.)));
    cx.run_until_parked();
    cx.clone()
}

/// F569: the second press falls where the first one did, at the end of the line
/// of the theme, whether that line is a short name or a long sentence.
#[gpui::test]
fn the_trash_of_the_theme_does_not_move(cx: &mut TestAppContext) {
    let name = "Thème du serveur : « Un thème au nom vraiment interminable ».";
    let sentence = "Ce serveur a un thème. Vous ne le voyez pas : « Ignorer les thèmes des \
                    serveurs » est coché dans vos réglages.";
    for current in [(name, true), (sentence, false)] {
        let mut rest = page(cx, view(current, false));
        let mut armed = page(cx, view(current, true));
        let at_rest = rest.debug_bounds("confirm").expect("trash");
        let then = armed.debug_bounds("confirm").expect("trash");
        assert_eq!(at_rest, then, "{current:?}");
        for cx in [&mut rest, &mut armed] {
            let line = cx.debug_bounds("theme-current").expect("the theme");
            let trash = cx.debug_bounds("confirm").expect("trash");
            assert!(line.right() <= trash.left(), "{line:?} {trash:?}");
            assert!(trash.top() < line.bottom() && line.top() < trash.bottom());
        }
        let question = armed.debug_bounds("question").expect("question");
        let line = armed.debug_bounds("theme-current").expect("the theme");
        assert!(line.right() <= question.left(), "{line:?} {question:?}");
    }
}
