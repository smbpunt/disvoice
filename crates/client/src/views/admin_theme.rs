//! "Theme" tab of the admin menu (F506): the theme of the server and its
//! preview, the file to choose, and what is asked or said before and after the
//! server is given it. All of it comes from the model.

use disvoice_client_core::app::{AdminThemeView, Intent, ServerThemeIntent};
use disvoice_client_core::i18n::ServerThemeLabel;
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::profile::pick_file;
use super::{theme_notice, theme_preview};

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
    let remove = view.remove.clone().map(|remove| {
        chip(
            "server-theme-remove",
            ServerThemeLabel::Remove.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(remove)),
            t,
        )
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.xl)
        .child(
            div()
                .text_color(t.color.text)
                .child(SharedString::from(view.current.clone())),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.md)
                .child(choose)
                .children(remove),
        )
}
