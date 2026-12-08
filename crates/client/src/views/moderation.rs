//! Menu de modération vocale de la fiche d'un participant (F108, F110,
//! F111), tel que le modèle le donne : il n'existe que pour un admin.

use disvoice_client_core::app::{ModerationAction, UserCardView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::widgets::caption;

/// Micro coupé (visible de tous) et actions de l'admin ; rien à dessiner
/// pour un membre qui regarde un participant non coupé.
pub(crate) fn render(user: &UserCardView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let muted = user.server_muted.then(|| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.danger_text)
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
            .gap(t.space.xs)
            .child(caption(VoiceLabel::ModerationTitle.text(ctx.lang), t))
            .child(div().flex().flex_wrap().gap(t.space.xs).children(actions))
    });
    if muted.is_none() && menu.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(t.space.md)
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
        ctx.theme,
    )
    .into_any_element()
}
