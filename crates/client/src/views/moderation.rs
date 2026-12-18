//! Voice actions of a member's card (F108, F110, F111, F310), as the model
//! gives them: they only exist for an admin, on another member in voice.

use disvoice_client_core::app::{ModerationAction, ModerationView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::widgets::caption;
use crate::theme::Theme;

/// Cut or restore the microphone, move, remove from voice.
pub(crate) fn render(voice: &ModerationView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let actions = std::iter::once(&voice.mute)
        .chain(&voice.moves)
        .chain(&voice.remove)
        .enumerate()
        .map(|(index, action)| button(index, action, ctx));
    titled(VoiceLabel::ModerationTitle.text(ctx.lang), actions, t)
}

/// A title over a wrapping row of chips: the voice actions and the
/// admin actions of the card.
pub(crate) fn titled(
    title: &str,
    actions: impl Iterator<Item = impl IntoElement>,
    t: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(title.to_owned(), t))
        .child(div().flex().flex_wrap().gap(t.space.xs).children(actions))
}

fn button(index: usize, action: &ModerationAction, ctx: &Ctx) -> gpui::AnyElement {
    chip(
        SharedString::from(format!("moderation-{index}")),
        action.label.clone(),
        false,
        Some(ctx.intents.on_click(action.intent.clone())),
        ctx.theme,
    )
    .into_any_element()
}
