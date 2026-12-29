//! Note of a playback in the thread (F539), in the place of the text of its
//! message: its pictogram, who asked for it, its title, how many items a
//! playlist added (F563) or why it was not played, and the way to the video
//! while it plays. Every text is drawn character for character. In the
//! sentence, only the title is clickable: it sends the model's action, which
//! asks before opening (F387).

use disvoice_client_core::app::{MessageId, NoteView};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::message::Painter;
use super::{Pen, see_video};
use crate::playback_icons;
use crate::tooltip::Tooltip;

pub(crate) fn render(id: MessageId, note: &NoteView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    let title = div()
        .id(SharedString::from(format!("note-{id}")))
        .max_w_full()
        .text_color(t.color.accent_text)
        .cursor_pointer()
        .hover(|style| style.underline())
        .whitespace_normal()
        .child(SharedString::from(note.title.clone()))
        .tooltip(Tooltip::text(note.address.clone()))
        .on_click(ctx.intents.on_click(note.open.clone()));
    let sentence = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(t.space.xs)
        .text_color(t.color.body)
        .child(
            svg()
                .path(playback_icons::kind(note.kind))
                .size(t.size.icon_sm)
                .flex_none()
                .text_color(t.color.accent_text),
        )
        .child(SharedString::from(note.lead.clone()))
        .child(title);
    let under = note.added.iter().chain(&note.refusal).map(|line| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.muted)
            .whitespace_normal()
            .child(SharedString::from(line.clone()))
    });
    let video = note.video.as_ref().map(|video| {
        let pen = Pen {
            theme: t,
            intents: ctx.intents,
        };
        see_video::render(format!("note-video-{id}"), video, pen)
    });
    div()
        .flex()
        .flex_col()
        .child(sentence)
        .children(under)
        .children(video)
}
