//! Sélecteur de source du partage d'écran (F117, F121), par-dessus la
//! fenêtre : liste des écrans et fenêtres (Windows), ou attente du
//! sélecteur du système (macOS) ; définition et rythme ; « Annuler ».

use disvoice_client_core::app::{Intent, PickerStageView, PickerView, ShareIntent, SourceItemView};
use disvoice_client_core::i18n::{CommonLabel, ShareLabel};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px, rgb, rgba,
};

use super::Ctx;
use super::controls::chip;
use super::modals::card;
use super::widgets::{ButtonKind, button, caption};
use crate::theme;

/// Voile et carte du sélecteur ; un clic sur le voile l'annule.
pub(crate) fn render(picker: &PickerView, ctx: &Ctx) -> AnyElement {
    let intents = ctx.intents.clone();
    div()
        .id("share-picker")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(theme::OVERLAY))
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, _| {
            intents.send(Intent::Share(ShareIntent::CancelPicker));
        })
        .child(
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(picker_card(picker, ctx)),
        )
        .into_any_element()
}

/// Contenu, réglages de qualité (F121) et « Annuler ».
fn picker_card(picker: &PickerView, ctx: &Ctx) -> Div {
    let share = |intent| ctx.intents.on_click(Intent::Share(intent));
    let body = match &picker.stage {
        PickerStageView::Loading => {
            caption(ShareLabel::SearchingSources.text(ctx.lang)).into_any_element()
        }
        PickerStageView::List(items) => source_list(items, ctx),
        PickerStageView::System => button(
            "share-system-picker",
            ShareLabel::ChooseSource.text(ctx.lang),
            ButtonKind::Primary,
            Some(share(ShareIntent::OpenSystemPicker)),
        )
        .into_any_element(),
        PickerStageView::Waiting(text) => {
            caption(SharedString::from(text.clone())).into_any_element()
        }
    };
    let quality = |id: &'static str, label: &str, intent| {
        chip(
            id,
            SharedString::from(label.to_owned()),
            false,
            picker.can_change_quality.then(|| share(intent)),
        )
    };
    card(ShareLabel::ShareScreen.text(ctx.lang))
        .child(body)
        .child(
            div()
                .flex()
                .gap_2()
                .child(quality(
                    "share-definition",
                    &picker.definition,
                    ShareIntent::ToggleDefinition,
                ))
                .child(quality(
                    "share-smoothness",
                    &picker.smoothness,
                    ShareIntent::ToggleSmoothness,
                )),
        )
        .child(div().flex().justify_end().child(button(
            "share-cancel",
            CommonLabel::Cancel.text(ctx.lang),
            ButtonKind::Secondary,
            Some(share(ShareIntent::CancelPicker)),
        )))
}

/// Sources proposées par le client : un clic partage la source.
fn source_list(items: &[SourceItemView], ctx: &Ctx) -> AnyElement {
    if items.is_empty() {
        return caption(ShareLabel::NoSource.text(ctx.lang)).into_any_element();
    }
    div()
        .id("share-sources")
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(320.))
        .overflow_y_scroll()
        .children(items.iter().map(|item| {
            div()
                .id(SharedString::from(format!("share-source-{}", item.index)))
                .flex()
                .flex_col()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme::HOVER_BG)))
                .child(
                    div()
                        .text_sm()
                        .truncate()
                        .child(SharedString::from(item.title.clone())),
                )
                .child(caption(SharedString::from(item.detail.clone())))
                .on_click(
                    ctx.intents
                        .on_click(Intent::Share(ShareIntent::Pick(item.index))),
                )
        }))
        .into_any_element()
}
