//! The question asked over the administration page before a change (F596, F609,
//! F614). Drawn over the page and not in its place: what was being done there
//! is found again.

use disvoice_client_core::app::{
    AdminQuestionView, ChangedChannelView, ChangedChannelsView, Intent,
};
use disvoice_client_core::i18n::CommonLabel;
use gpui::{
    Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::by_tab;
use super::modals::{buttons, card, paragraph};
use super::widgets::{ButtonKind, button, caption};
use crate::keys::ADMIN_QUESTION;
use crate::theme::Theme;

/// The window, and what darkens the page under it. A press beside it is
/// reported to the model, which closes it (F68). Its text scrolls when it is
/// higher than the page: its buttons stay in sight.
pub(super) fn window(view: &AdminQuestionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let text = div()
        .id("question-text")
        .flex()
        .flex_col()
        .gap(t.space.md)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(
            view.lines
                .iter()
                .map(|line| paragraph(line.clone(), t).flex_none()),
        )
        .children(view.channels.iter().map(|changed| channels(changed, t)));
    let window = card(&view.title, t)
        .debug_selector(|| "admin-question".into())
        .key_context(ADMIN_QUESTION)
        .max_w_full()
        .max_h_full()
        // A press in it does not reach what is around.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(text)
        .child(answers(view, ctx).flex_none());
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(t.space.x4l)
        .bg(t.color.overlay)
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, _| {
            intents.send(Intent::DismissOutside);
        })
        .child(window)
}

/// Channels to which the same happens: what, each of them, then what goes for
/// them all.
fn channels(view: &ChangedChannelsView, t: &Theme) -> Div {
    let said = |text: &String| paragraph(text.clone(), t);
    div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(t.space.md)
        .children(view.heading.as_ref().map(said))
        .children(view.rows.iter().map(|row| channel(row, t)))
        .children(view.more.as_ref().map(said))
        .children(view.leaving.as_ref().map(said))
}

/// A channel: its name, then what is true today and what would be.
fn channel(view: &ChangedChannelView, t: &Theme) -> Div {
    let line = |text: &String| caption(text.clone(), t).whitespace_normal();
    let name = div()
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(view.name.clone()));
    div()
        .debug_selector(|| "question-channel".into())
        .flex()
        .flex_col()
        .min_w_0()
        .child(name)
        .child(line(&view.before))
        .child(line(&view.after))
}

/// "Annuler", then what says yes, greyed while it cannot be sent.
fn answers(view: &AdminQuestionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let cancel = button(
        "question-cancel",
        CommonLabel::Cancel.text(ctx.lang),
        ButtonKind::Secondary,
        Some(ctx.intents.on_click(Intent::Cancel)),
        t,
    )
    .debug_selector(|| "question-cancel".into());
    let agree = button(
        "question-agree",
        view.agree.clone(),
        ButtonKind::Danger,
        view.confirm
            .as_ref()
            .map(|confirm| ctx.intents.on_click(confirm.clone())),
        t,
    )
    .debug_selector(|| "question-agree".into());
    let agree = match view.confirm {
        Some(_) => by_tab(agree, t),
        None => agree,
    };
    buttons(t).child(by_tab(cancel, t)).child(agree)
}
