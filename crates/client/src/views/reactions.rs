//! Reaction badges under a message (F206): mine put
//! first, a click that adds or removes (F207), and the "who
//! reacted" tooltip on hover, each nickname opening its card (F308), with
//! "Retirer" for an admin (F208, F210). The tooltip content comes from the
//! model: hovering only opens and closes it.

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{CardTarget, ChipView, ReactionsView, TipView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Corner, Div, InteractiveElement as _, InteractiveText, IntoElement,
    MouseButton, MouseUpEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, Window, anchored, deferred, div,
};

use super::message::Painter;
use super::widgets::{TIP_LAYER, link, raised};

/// Button of the last release over a text that holds clickable ranges.
/// A range of an `InteractiveText` clicks with any button and only
/// forgets its press when its own release handler runs: the release goes
/// through untouched, and the click callback keeps the left button only.
#[derive(Clone, Default)]
struct Released(Rc<Cell<Option<MouseButton>>>);

impl Released {
    /// Handler to put, in capture, on what holds the text: it runs before
    /// the click callback of the same release.
    fn record(&self) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
        let cell = Rc::clone(&self.0);
        move |event, _, _| cell.set(Some(event.button))
    }

    /// Was the release that clicks the left button?
    fn left(&self) -> bool {
        self.0.get() == Some(MouseButton::Left)
    }
}

/// Row of the badges of a message; nothing without reactions.
pub(crate) fn chips(
    id: impl std::fmt::Display,
    view: &ReactionsView,
    ctx: &Painter<'_>,
) -> Option<Div> {
    if view.chips.is_empty() {
        return None;
    }
    let t = ctx.theme;
    let key = id.to_string();
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.xs)
            .pt(t.space.xs)
            .children(view.chips.iter().map(|chip| chip_view(&key, chip, ctx))),
    )
}

fn chip_view(key: &str, chip: &ChipView, ctx: &Painter<'_>) -> AnyElement {
    let t = ctx.theme;
    let (background, border, text) = if chip.mine {
        (t.color.selected, t.color.accent, t.color.accent_text)
    } else {
        (t.color.field, t.color.border, t.color.secondary)
    };
    let intents = ctx.intents.clone();
    let (enter, leave) = (chip.enter.clone(), chip.leave.clone());
    div()
        .id(SharedString::from(format!(
            "reaction-{key}-{}",
            chip.emoji.as_str()
        )))
        .relative()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .cursor_pointer()
        .hover(|style| style.border_color(t.color.border_strong))
        .child(div().text_size(t.text.md).child(chip.emoji.as_str()))
        .child(
            div()
                .text_size(t.text.xs)
                .font_weight(t.weight.semibold)
                .text_color(text)
                .child(SharedString::from(chip.count.clone())),
        )
        .on_hover(move |hovered, _, _| {
            intents.send(if *hovered {
                enter.clone()
            } else {
                leave.clone()
            })
        })
        .on_click(ctx.intents.on_click_here(chip.toggle.clone()))
        .when_some(chip.tip.as_ref(), |row, tip| {
            row.child(tip_view(key, chip, tip, ctx))
        })
        .into_any_element()
}

/// Tooltip above the badge, painted after the thread; hovering it
/// keeps it open, to reach "Retirer".
fn tip_view(key: &str, chip: &ChipView, tip: &TipView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let (enter, leave) = (tip.enter.clone(), tip.leave.clone());
    let body = raised(t)
        .id(SharedString::from(format!(
            "reactors-{key}-{}",
            chip.emoji.as_str()
        )))
        .occlude()
        .max_w(t.emoji.tip_width)
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .px(t.space.lg)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .font_family(t.font.ui)
        .text_size(t.text.sm)
        .text_color(t.color.text)
        .whitespace_normal()
        .child(names(key, chip, tip, ctx))
        .children(tip.remove.as_ref().map(|remove| {
            link(
                SharedString::from(format!("clear-{key}-{}", chip.emoji.as_str())),
                remove.label.clone(),
                ctx.intents.on_click_here(remove.intent.clone()),
                t,
            )
        }))
        .on_hover(move |hovered, _, _| {
            intents.send(if *hovered {
                enter.clone()
            } else {
                leave.clone()
            })
        });
    deferred(
        anchored()
            .anchor(Corner::BottomLeft)
            .snap_to_window()
            .child(body),
    )
    .with_priority(TIP_LAYER)
}

/// Who reacted; each nickname opens its card on a left click (F308).
fn names(key: &str, chip: &ChipView, tip: &TipView, ctx: &Painter<'_>) -> AnyElement {
    let text = StyledText::new(tip.text.clone());
    if tip.people.is_empty() {
        return text.into_any_element();
    }
    let id = format!("reactor-names-{key}-{}", chip.emoji.as_str());
    let ranges = tip.people.iter().map(|(range, _)| range.clone()).collect();
    let cards: Vec<CardTarget> = tip.people.iter().map(|(_, card)| *card).collect();
    let intents = ctx.intents.clone();
    let released = Released::default();
    let left = released.clone();
    let names = InteractiveText::new(SharedString::from(id), text).on_click(
        ranges,
        move |index, window, cx| {
            if let Some(card) = cards.get(index).filter(|_| left.left()) {
                cx.stop_propagation();
                intents.open_card(*card, window.mouse_position(), window);
            }
        },
    );
    div()
        .capture_any_mouse_up(released.record())
        .child(names)
        .into_any_element()
}
