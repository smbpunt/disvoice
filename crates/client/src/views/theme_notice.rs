//! What an import or a removal of a theme says (F500, F501, F503, F504): the
//! sentence, the problems with their line, the buttons. A long list scrolls by
//! itself and pushes nothing out of the window.

use disvoice_client_core::app::{
    Intent, ThemeIntent, ThemeNoticeLine, ThemeNoticeTone, ThemeNoticeView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::{caption, card_surface};
use crate::theme::Theme;

/// Rows that a list shows whole; beyond, it scrolls in a fixed height.
const SHORT_LIST: usize = 3;

pub(crate) fn render(notice: &ThemeNoticeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let ink = match notice.tone {
        ThemeNoticeTone::Plain => t.color.text,
        ThemeNoticeTone::Failure => t.color.alert_text,
    };
    let rows = notice
        .lines
        .iter()
        .map(|problem| line(problem, t))
        .collect();
    card_surface(t)
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.xl)
        .child(
            div()
                .text_color(ink)
                .child(SharedString::from(notice.text.clone())),
        )
        .when(!notice.lines.is_empty(), |card| {
            card.child(scrolling("theme-problems", rows, t))
        })
        .children(notice.more.clone().map(|more| caption(more, t)))
        .children(buttons(notice, ctx))
}

/// Line of the file and key, then what is wrong.
fn line(problem: &ThemeNoticeLine, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .text_size(t.text.sm)
        .child(caption(problem.place.clone(), t))
        .child(
            div()
                .text_color(t.color.body)
                .child(SharedString::from(problem.text.clone())),
        )
}

/// "Yes" and "no" of a question, or "Close"; nothing while a theme is being
/// imported.
fn buttons(notice: &ThemeNoticeView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let dismiss = notice.dismiss.clone()?;
    let accept = notice.accept.as_ref().map(|accept| {
        let on_click = ctx.intents.on_click(accept.intent.clone());
        if accept.removes {
            danger_chip("theme-accept", accept.label.clone(), on_click, t)
        } else {
            chip(
                "theme-accept",
                accept.label.clone(),
                true,
                Some(on_click),
                t,
            )
        }
    });
    let give_up = ctx.intents.on_click(Intent::Theme(ThemeIntent::Dismiss));
    Some(div().flex().gap(t.space.md).children(accept).child(chip(
        "theme-dismiss",
        dismiss,
        false,
        Some(give_up),
        t,
    )))
}

/// Rows one under the other; a long list scrolls in a bounded height, and
/// the wheel over it does not move the page.
pub(crate) fn scrolling(id: &'static str, rows: Vec<Div>, t: &Theme) -> AnyElement {
    let long = rows.len() > SHORT_LIST;
    let list = div().flex().flex_col().gap(t.space.md).children(rows);
    if !long {
        return list.into_any_element();
    }
    list.id(id)
        .flex_none()
        .max_h(t.size.settings_list)
        .overflow_y_scroll()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .into_any_element()
}
