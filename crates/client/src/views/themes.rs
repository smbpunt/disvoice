//! Themes in the "Appearance" tab (F494, F498, F500 to F504): the menu and the
//! preview side by side, the import and what it says, the imported themes to
//! remove, "Fixed backdrop", "Ignore server themes" (F510). What is offered and said comes from the model.

use disvoice_client_core::app::{
    AppearanceView, ImportedThemeView, Intent, ThemeIntent, ThemeWorkView,
};
use disvoice_client_core::i18n::{CommonLabel, ThemeLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, toggle};
use super::profile::pick_file;
use super::select::select;
use super::widgets::{caption, one_line, section_label};
use super::{theme_notice, theme_preview};

pub(crate) fn render(view: &AppearanceView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let importing = view.theme_work == ThemeWorkView::Importing;
    let notice = view.theme_work.notice(ctx.lang);
    let (fixed, ignore) = (&view.fixed_backdrop, &view.ignore_server_themes);
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(
            div()
                .flex()
                .items_start()
                .gap(t.space.x4l)
                .child(choice(view, importing, ctx))
                .child(theme_preview::render(ctx, cx)),
        )
        .children(notice.map(|notice| theme_notice::render(&notice, ctx)))
        .when(!view.imported.is_empty(), |part| {
            part.child(imported(&view.imported, importing, ctx))
        })
        .child(toggle(
            "fixed-backdrop",
            &fixed.label,
            fixed.on,
            fixed.intent.clone(),
            ctx,
        ))
        .child(toggle(
            "ignore-server-themes",
            &ignore.label,
            ignore.on,
            ignore.intent.clone(),
            ctx,
        ))
}

/// The menu, why the chosen theme does not apply, and "Import a theme".
fn choice(view: &AppearanceView, importing: bool, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let pick = pick_file(ctx.intents.clone(), |file| {
        Intent::Theme(ThemeIntent::Import(file))
    });
    let problem = view.theme_problem.clone().map(|problem| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.alert_text)
            .child(SharedString::from(problem))
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.xl)
        .child(select(&view.theme, ctx))
        .children(problem)
        .child(div().flex().child(chip(
            "theme-import",
            ThemeLabel::Import.text(ctx.lang),
            false,
            (!importing).then_some(pick),
            t,
        )))
}

/// The imported themes, each with "Remove": those that cannot be chosen any
/// more too.
fn imported(themes: &[ImportedThemeView], importing: bool, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let rows = themes.iter().enumerate();
    let rows = rows.map(|(rank, theme)| {
        let name = one_line(theme.label(ctx.lang));
        let problem = theme.problem(ctx.lang).map(|problem| caption(problem, t));
        let remove = (!importing).then(|| ctx.intents.on_click(theme.remove.clone()));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(t.space.md)
            .child(div().flex_1().min_w_0().child(name).children(problem))
            .child(
                chip(
                    SharedString::from(format!("theme-remove-{rank}")),
                    CommonLabel::Remove.text(ctx.lang),
                    false,
                    remove,
                    t,
                )
                .flex_none(),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(ThemeLabel::ImportedTitle.text(ctx.lang), t))
        .child(theme_notice::scrolling(
            "imported-themes",
            rows.collect(),
            t,
        ))
}
