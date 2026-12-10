//! Screen share source picker (F117, F121), over the
//! window: list of screens and windows (Windows), or wait for the
//! system picker (macOS); definition and frame rate; "Annuler".

use disvoice_client_core::app::{Intent, PickerStageView, PickerView, ShareIntent, SourceItemView};
use disvoice_client_core::i18n::{CommonLabel, ShareLabel};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::chip;
use super::modals::card;
use super::widgets::{ButtonKind, button, caption};

/// Scrim and card of the picker; a click on the scrim cancels it.
pub(crate) fn render(picker: &PickerView, ctx: &Ctx) -> AnyElement {
    let intents = ctx.intents.clone();
    div()
        .id("share-picker")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(ctx.theme.color.overlay)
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

/// Content, quality settings (F121) and "Annuler".
fn picker_card(picker: &PickerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let share = |intent| ctx.intents.on_click(Intent::Share(intent));
    let body = picker_body(picker, ctx);
    let quality = |id: &'static str, label: &str, intent| {
        chip(
            id,
            SharedString::from(label.to_owned()),
            false,
            picker.can_change_quality.then(|| share(intent)),
            t,
        )
    };
    card(ShareLabel::ShareScreen.text(ctx.lang), t)
        .child(body)
        .child(
            div()
                .flex()
                .gap(t.space.md)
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
            t,
        )))
}

/// What the picker shows at its step: search, list, button of the
/// system picker, or wait.
fn picker_body(picker: &PickerView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    match &picker.stage {
        PickerStageView::Loading => {
            caption(ShareLabel::SearchingSources.text(ctx.lang), t).into_any_element()
        }
        PickerStageView::List(items) => source_list(items, ctx),
        PickerStageView::System => button(
            "share-system-picker",
            ShareLabel::ChooseSource.text(ctx.lang),
            ButtonKind::Primary,
            Some(
                ctx.intents
                    .on_click(Intent::Share(ShareIntent::OpenSystemPicker)),
            ),
            t,
        )
        .into_any_element(),
        PickerStageView::Waiting(text) => {
            caption(SharedString::from(text.clone()), t).into_any_element()
        }
    }
}

/// Sources offered by the client: a click shares the source.
fn source_list(items: &[SourceItemView], ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    if items.is_empty() {
        return caption(ShareLabel::NoSource.text(ctx.lang), t).into_any_element();
    }
    let hover = t.color.hover;
    div()
        .id("share-sources")
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .max_h(t.size.dialog_list)
        .overflow_y_scroll()
        .children(items.iter().map(|item| {
            div()
                .id(SharedString::from(format!("share-source-{}", item.index)))
                .flex()
                .flex_col()
                .px(t.space.md)
                .py(t.space.xs)
                .rounded(t.radius.md)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.medium)
                        .truncate()
                        .child(SharedString::from(item.title.clone())),
                )
                .child(caption(SharedString::from(item.detail.clone()), t))
                .on_click(
                    ctx.intents
                        .on_click(Intent::Share(ShareIntent::Pick(item.index))),
                )
        }))
        .into_any_element()
}
