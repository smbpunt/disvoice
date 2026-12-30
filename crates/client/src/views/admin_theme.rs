//! "Theme" tab of the admin menu (F506): the theme of the server and its
//! preview, the file to choose, and what is asked or said before and after the
//! server is given it. All of it comes from the model.

use disvoice_client_core::app::{AdminThemeView, Intent, ServerThemeIntent};
use gpui::{App, Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::profile::pick_file;
use super::widgets::{Look, confirm};
use super::{theme_notice, theme_preview};
use crate::theme::Theme;

pub(crate) fn theme_tab(view: &AdminThemeView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let preview = view.preview.as_ref();
    let preview = preview.map(|preview| theme_preview::render_other(preview, ctx, cx));
    let notice = view.notice.as_ref();
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(
            div()
                .flex()
                .items_start()
                .gap(t.space.x4l)
                .child(in_place(view, ctx))
                .children(preview),
        )
        .children(notice.map(|notice| theme_notice::render(notice, ctx)))
}

/// The theme in place, and what can be done with it.
fn in_place(view: &AdminThemeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let server = view.server;
    let pick = pick_file(ctx.intents.clone(), move |file| {
        Intent::ServerTheme(ServerThemeIntent::Choose(server, file))
    });
    let choose = chip(
        "server-theme-choose",
        view.choose.clone(),
        false,
        view.choosable.then_some(pick),
        t,
    );
    let remove = view.remove.as_ref();
    let remove = remove.map(|view| confirm(view, Look::Trash, ctx.intents, t));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.xl)
        .child(current(view, remove, t))
        .child(div().flex().child(choose))
}

/// The line of the theme in place, its trash at the end: nothing moves it from
/// one press to the other, however narrow the window (F569). A name is cut, a
/// sentence wraps.
fn current(view: &AdminThemeView, remove: Option<Div>, t: &Theme) -> Div {
    let text = div()
        .debug_selector(|| "theme-current".into())
        .flex_1()
        .min_w_0()
        .text_color(t.color.text)
        .child(SharedString::from(view.current.clone()));
    let text = if view.named {
        text.truncate()
    } else {
        text.whitespace_normal()
    };
    div()
        .flex()
        .items_start()
        .gap(t.space.md)
        .child(text)
        .children(remove)
}
