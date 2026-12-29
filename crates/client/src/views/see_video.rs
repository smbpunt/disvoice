//! The way from the note of a video to the video (F539), under the note in the
//! thread, among the results of a search and the pinned messages: the button,
//! then what it leads to.

use disvoice_client_core::app::SeeVideoView;
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Pen;
use super::playback::icon_box;
use super::widgets::clickable;
use crate::icons;

/// `id`: its name for GPUI, that of the message it is under. A click goes no
/// further: a row that jumps to its message stays put.
pub(crate) fn render(id: String, view: &SeeVideoView, pen: Pen<'_>) -> Div {
    let t = pen.theme;
    let label = div()
        .min_w_0()
        .whitespace_normal()
        .child(SharedString::from(view.label.clone()));
    let base = icon_box(id, icons::VIDEO, t)
        .max_w_full()
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .text_color(t.color.text)
        .child(label);
    let on_click = pen.intents.on_click_here(view.intent.clone());
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.md)
        .pt(t.space.md)
        .child(clickable(base, Some(on_click), t))
        .child(
            div()
                .text_size(t.text.sm)
                .text_color(t.color.muted)
                .child(SharedString::from(view.state.clone())),
        )
}
