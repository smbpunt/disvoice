//! Status menu of my avatar of the bottom panel (F284): the four statuses,
//! each with its badge, the chosen one marked; a click chooses it for all
//! my servers. "Do not disturb" is two clicks away (S2).

use disvoice_client_core::app::{Intent, ProfileIntent, StatusChoiceView, StatusMenuView};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::widgets::{floating_menu, raised, status_badge};

/// Open menu, laid above the bottom panel that contains it; nothing when
/// it is closed.
pub(crate) fn render(menu: &StatusMenuView, ctx: &Ctx) -> Option<impl IntoElement> {
    let choices = menu.choices.as_deref()?;
    let t = ctx.theme;
    let body = raised(t)
        .absolute()
        .bottom_full()
        .left_0()
        .right_0()
        .mb(t.space.xs)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .children(choices.iter().map(|choice| row(choice, ctx)));
    Some(floating_menu(body))
}

/// A status: its badge, its name, a check mark when it is the chosen one.
fn row(choice: &StatusChoiceView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let weight = if choice.chosen {
        t.weight.semibold
    } else {
        t.weight.medium
    };
    div()
        .id(SharedString::from(format!("status-{:?}", choice.status)))
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .text_size(t.text.md)
        .text_color(t.color.text)
        .font_weight(weight)
        .hover(move |style| style.bg(hover))
        .child(status_badge(choice.status, t))
        .child(
            div()
                .flex_1()
                .child(SharedString::from(choice.label.clone())),
        )
        .children(choice.chosen.then(|| check(ctx)))
        .on_click(
            ctx.intents
                .on_click_here(Intent::Profile(ProfileIntent::ChooseStatus(choice.status))),
        )
}

/// Mark of the chosen status.
fn check(ctx: &Ctx) -> Div {
    div()
        .text_size(ctx.theme.text.caption)
        .text_color(ctx.theme.color.muted)
        .child("\u{2713}")
}
