//! Search (F220 to F224), as the model prepared it: the bar of the top row
//! (magnifier and one-line field), and in the right column the choice of
//! scope then the results, with the excerpt of each. Nothing is decided
//! here. Clicks in the column leave the focus where it is.

use disvoice_client_core::app::{
    Field, Intent, SearchBody, SearchFailureView, SearchIntent, SearchItemView, SearchMore,
    SearchView,
};
use disvoice_client_core::i18n::{ChatText, CommonLabel, SearchLabel, ServersLabel};
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::controls::chip;
use super::pins::excerpt;
use super::widgets::{caption, channel_sign, keep_focus, link, section_label};
use super::{Ctx, Pen, see_video};
use crate::icons;
use crate::keys::Cancel;

/// Search bar of the top row (F220): the magnifier, then the field; Enter
/// launches (through the field), Escape in the field closes the search.
/// `bar_width` wide, it shrinks with the window down to `bar_min_width`.
pub(crate) fn bar(ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let field = div()
        .flex_1()
        .min_w_0()
        .on_action(move |_: &Cancel, _, _| {
            intents.send(Intent::Search(SearchIntent::Close));
        })
        .child(ctx.input(Field::Search, cx));
    div()
        .flex()
        .flex_shrink()
        .items_center()
        .gap(t.space.sm)
        .w(t.search.bar_width)
        .min_w(t.search.bar_min_width)
        .child(
            svg()
                .flex_none()
                .path(icons::SEARCH)
                .size(t.size.icon)
                .text_color(t.color.muted),
        )
        .child(field)
}

/// « Ce canal » and « Tout le serveur », at the top of the results (F220):
/// a click relaunches the shown search with this scope.
fn scopes(search: &SearchView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let chips = search.scopes.iter().enumerate().map(|(index, scope)| {
        chip(
            SharedString::from(format!("search-scope-{index}")),
            scope.label.clone(),
            scope.selected,
            Some(ctx.intents.on_click(scope.intent.clone())),
            t,
        )
        .flex_none()
        .on_mouse_down(MouseButton::Left, keep_focus)
    });
    div()
        .flex()
        .flex_wrap()
        .gap(t.space.sm)
        .px(t.space.md)
        .pb(t.space.sm)
        .children(chips)
}

/// Column title: "Résultats" and the button that closes the
/// search.
pub(crate) fn title(search: &SearchView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(section_label(SearchLabel::Title.text(ctx.lang), t))
        .child(
            link(
                "search-close",
                CommonLabel::Close.text(ctx.lang),
                ctx.intents.on_click(search.close.clone()),
                t,
            )
            .on_mouse_down(MouseButton::Left, keep_focus),
        )
}

/// Choice of scope then results, under the title of the right column
/// (F220, F222).
pub(crate) fn list(search: &SearchView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let note = |text: &str| {
        caption(text.to_owned(), t)
            .px(t.space.md)
            .into_any_element()
    };
    let body: Vec<AnyElement> = match &search.body {
        SearchBody::TooShort => vec![note(SearchLabel::TooShort.text(ctx.lang))],
        SearchBody::Searching => vec![note(SearchLabel::Searching.text(ctx.lang))],
        SearchBody::Empty => vec![note(SearchLabel::Empty.text(ctx.lang))],
        SearchBody::Failed(failure) => {
            vec![failed("search-retry", failure, ctx).into_any_element()]
        }
        SearchBody::Items(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| row(index, item, ctx).into_any_element())
            .collect(),
    };
    let results = div()
        .id("search-results")
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(body)
        .children(more(&search.more, ctx));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(scopes(search, ctx))
        .child(results)
}

/// A result: its heading, channel, excerpt; a click outside the author
/// jumps to the message (F214).
fn row(index: usize, item: &SearchItemView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let video = item.video.as_ref();
    let video = video
        .map(|video| see_video::render(format!("search-video-{index}"), video, Pen::from(ctx)));
    let mark = channel_sign(item.channel_kind);
    div()
        .id(SharedString::from(format!("search-result-{index}")))
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(heading(index, item, ctx))
        .child(
            div()
                .truncate()
                .text_size(t.text.xs)
                .text_color(t.color.muted)
                .child(SharedString::from(format!("{mark} {}", item.channel))),
        )
        .child(
            div()
                .truncate()
                .text_size(t.text.sm)
                .child(excerpt(&item.excerpt, t)),
        )
        .children(video)
        .on_mouse_down(MouseButton::Left, keep_focus)
        .on_click(ctx.intents.on_click(item.jump.clone()))
}

/// Author, whose card a click on them opens without jumping (F308), and
/// date of a result.
fn heading(index: usize, item: &SearchItemView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .min_w_0()
        .child(
            div()
                .id(SharedString::from(format!("search-author-{index}")))
                .truncate()
                .text_size(t.text.md)
                .font_weight(t.weight.medium)
                .text_color(t.color.text)
                .hover(|style| style.underline())
                .on_click(ctx.intents.on_open_card(item.author_card))
                .child(SharedString::from(item.author.clone())),
        )
        .child(
            div()
                .flex_none()
                .text_size(t.text.xs)
                .text_color(t.color.muted)
                .child(SharedString::from(item.time.clone())),
        )
}

/// Failure of a page: its reason and "Réessayer".
fn failed(id: &'static str, failure: &SearchFailureView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .px(t.space.md)
        .child(caption(failure.text.clone(), t).text_color(t.color.alert_text))
        .child(
            link(
                id,
                ServersLabel::Retry.text(ctx.lang),
                ctx.intents.on_click(failure.retry.clone()),
                t,
            )
            .on_mouse_down(MouseButton::Left, keep_focus),
        )
}

/// Bottom of the list: "Voir plus de résultats", loading, or failure.
fn more(more: &SearchMore, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let row = div().flex().justify_center().py(t.space.md);
    match more {
        SearchMore::Complete => None,
        SearchMore::More(intent) => Some(
            row.child(
                link(
                    "search-more",
                    SearchLabel::More.text(ctx.lang),
                    ctx.intents.on_click(intent.clone()),
                    t,
                )
                .on_mouse_down(MouseButton::Left, keep_focus),
            ),
        ),
        SearchMore::Loading => Some(row.child(caption(ChatText::Loading.text(ctx.lang), t))),
        SearchMore::Failed(failure) => Some(row.child(failed("search-more-retry", failure, ctx))),
    }
}
