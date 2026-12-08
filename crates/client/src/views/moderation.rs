//! Menu de modération vocale de la fiche d'un participant (F108, F110,
//! F111), tel que le modèle le donne : il n'existe que pour un admin.

use disvoice_client_core::app::{ModerationAction, UserCardView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, rgb};

use super::Ctx;
use super::controls::chip;
use super::widgets::caption;
use crate::theme;

/// Micro coupé (visible de tous) et actions de l'admin ; rien à dessiner
/// pour un membre qui regarde un participant non coupé.
pub(crate) fn render(user: &UserCardView, ctx: &Ctx) -> Option<Div> {
    let muted = user.server_muted.then(|| {
        div()
            .text_sm()
            .text_color(rgb(theme::DANGER))
            .child(VoiceLabel::MicMutedByAdmin.text(ctx.lang))
    });
    let menu = user.moderation.as_ref().map(|menu| {
        let actions = std::iter::once(&menu.mute)
            .chain(&menu.moves)
            .chain(&menu.remove)
            .enumerate()
            .map(|(index, action)| button(index, action, ctx));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption(VoiceLabel::ModerationTitle.text(ctx.lang)))
            .child(div().flex().flex_wrap().gap_1().children(actions))
    });
    if muted.is_none() && menu.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(muted)
            .children(menu),
    )
}

fn button(index: usize, action: &ModerationAction, ctx: &Ctx) -> gpui::AnyElement {
    chip(
        SharedString::from(format!("moderation-{index}")),
        action.label.clone(),
        false,
        Some(ctx.intents.on_click(action.intent.clone())),
    )
    .into_any_element()
}
