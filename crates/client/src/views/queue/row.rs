//! A row of a queue (F567): as wide as the list, its button at the right edge
//! whatever the title, which slides under the pointer when it is too long.

use disvoice_client_core::app::QueueItemView;
use disvoice_client_core::desktop::MotionPreference;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use crate::icons;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;
use crate::views::controls::{by_tab, tool_button};
use crate::views::widgets::{PointedRow, SlidingLine, caption};

/// Number, title, who asked for it, "Retirer".
/// All the same height, with the room of the line that shows where a dragged
/// row would go. The list lays each row out by itself and does not stretch it:
/// its width is said here.
pub(super) fn row(
    item: &QueueItemView,
    (pointed, motion): (&PointedRow, MotionPreference),
    (intents, t): (&Intents, &Theme),
) -> Stateful<Div> {
    let title = SlidingLine::new(
        SharedString::from(format!("queue-title-{}", item.entry)),
        item.playing.title.clone(),
        pointed,
        motion,
    );
    let (cut, whole) = (title.cut(), SharedString::from(&item.playing.title));
    let title = div()
        .min_w_0()
        .text_size(t.text.sm)
        .text_color(t.color.text)
        .child(title);
    div()
        .id(SharedString::from(format!("queue-item-{}", item.entry)))
        .debug_selector(|| format!("queue-item-{}", item.entry))
        .flex()
        .flex_none()
        .w_full()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .border_y(t.size.border_thick)
        .border_color(t.color.transparent)
        .child(caption(item.number.to_string(), t).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(caption(item.details.clone(), t).truncate()),
        )
        .children(remove(item, intents, t))
        // The title that cannot slide (X155).
        .when(motion == MotionPreference::Reduced, |row| {
            row.tooltip(Tooltip::if_cut(cut, whole))
        })
}

/// "Retirer", for whoever may: a cross, with its frame for the keyboard.
fn remove(item: &QueueItemView, intents: &Intents, t: &Theme) -> Option<Stateful<Div>> {
    let (label, intent) = item.remove.clone()?;
    let id = SharedString::from(format!("queue-remove-{}", item.entry));
    let button = tool_button(id, icons::REMOVE, &label, t)
        .debug_selector(|| format!("queue-remove-{}", item.entry))
        .border(t.size.border)
        .border_color(t.color.transparent)
        .on_click(intents.on_click_here(intent));
    Some(by_tab(button, t))
}
