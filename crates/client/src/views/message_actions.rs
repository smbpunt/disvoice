//! Actions of a message (F226, F227), as the model lists them: the hover
//! bar over the top right corner of the message, then the menu opened by a
//! right click or by "…". Nothing is decided here: which actions, in which
//! order, and whether the menu is open come from the model; only the point
//! where the menu was asked for is kept here.

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{
    ActionEffect, Intent, MessageActionView, MessageId, MessageMenuIntent, MessageView,
};
use disvoice_client_core::i18n::ActionLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ClipboardItem, Corner, Div, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, svg,
};

use super::message::Painter;
use super::widgets::{Look, confirm, menu_at, raised};
use crate::icons;
use crate::intents::Intents;
use crate::tooltip::Tooltip;

/// What opened the menu: where it hangs from the point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Opener {
    /// Right click: the menu opens down and right of the pointer.
    #[default]
    Pointer,
    /// "…", at the right of the bar: the menu opens down and left of the
    /// pointer, from the button.
    More,
}

/// Point of the window where the open menu of a message is drawn, written
/// by the click that asks for it (F226). Shared by the thread list and the
/// messages it draws.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuAnchor(Rc<Cell<(Point<Pixels>, Opener)>>);

impl MenuAnchor {
    fn set(&self, at: Point<Pixels>, opener: Opener) {
        self.0.set((at, opener));
    }

    /// Point and corner of the menu on it.
    pub(crate) fn get(&self) -> (Point<Pixels>, Corner) {
        let (at, opener) = self.0.get();
        let corner = match opener {
            Opener::Pointer => Corner::TopLeft,
            Opener::More => Corner::TopRight,
        };
        (at, corner)
    }

    /// Right click on a message: its menu opens at the pointer.
    pub(crate) fn on_right_click(
        &self,
        id: MessageId,
        intents: &Intents,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        self.on_right_click_sending(Intent::MessageMenu(MessageMenuIntent::Open(id)), intents)
    }

    /// Right click that opens a menu of the model at the pointer: the
    /// point is kept, `open` goes to the model, the click goes no further.
    pub(crate) fn on_right_click_sending(
        &self,
        open: Intent,
        intents: &Intents,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let (anchor, intents) = (self.clone(), intents.clone());
        move |event, _, cx| {
            cx.stop_propagation();
            anchor.set(event.position, Opener::Pointer);
            intents.send(open.clone());
        }
    }
}

/// Bar of icons over the top right corner of the message, shown while the
/// pointer is over the message or while its menu is open. Absolutely
/// placed: the text does not move and the height does not change.
pub(crate) fn bar(message: &MessageView, ctx: &Painter<'_>, group: SharedString) -> Div {
    let t = ctx.theme;
    let id = message.id;
    let more = button(
        format!("message-more-{id}"),
        icons::ELLIPSIS,
        ActionLabel::More.text(ctx.lang).to_owned(),
        ctx,
    )
    .on_mouse_down(MouseButton::Left, open_from_more(message, ctx));
    raised(t)
        .absolute()
        .top_0()
        .right(t.space.md)
        .flex()
        .items_center()
        .gap(t.space.hair)
        .p(t.space.hair)
        .rounded(t.radius.md)
        .map(|bar| {
            if message.menu_open() {
                bar
            } else {
                bar.invisible().group_hover(group, |style| style.visible())
            }
        })
        // A press between the buttons stays on the bar: it does not reach
        // the quoted line or a link under it. Registered only while the bar
        // is shown (a hidden element takes no listener), so the corner
        // stays clickable at rest. The buttons, drawn after, act first.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(message.bar.iter().map(|action| {
            button(
                format!("message-{id}-{:?}", action.action),
                icons::message_action(action.action),
                action.label.clone(),
                ctx,
            )
            .on_click(choose(action, ctx.intents))
        }))
        .child(more)
}

/// Menu of message `id`: "Copier" if text is selected, every permitted action, icon and text,
/// what takes two presses set apart at the end, in red. A press outside closes it; a
/// left press does nothing else (it is stopped in the capture phase, before
/// anything under it but the title bar, F556), while a right press goes on to open the menu of the
/// message under it.
pub(crate) fn menu(
    id: MessageId,
    actions: &[MessageActionView],
    ctx: &Painter<'_>,
) -> impl IntoElement {
    let t = ctx.theme;
    let (usual, apart): (Vec<_>, Vec<_>) = actions
        .iter()
        .partition(|action| !action.action.is_destructive());
    let (intents, zones) = (ctx.intents.clone(), ctx.title_zones.clone());
    let body = raised(t)
        .w(t.size.message_menu)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .font_family(t.font.ui)
        .text_size(t.text.md)
        .children(copy_selection(ctx))
        .children(
            usual
                .into_iter()
                .map(|action| action_entry(id, action, ctx)),
        )
        .when(!apart.is_empty(), |menu| {
            menu.child(
                div()
                    .h(t.size.border)
                    .mx(t.space.sm)
                    .my(t.space.xs)
                    .bg(t.color.divider),
            )
        })
        .children(apart.into_iter().filter_map(|action| match &action.effect {
            ActionEffect::Confirm(view) => {
                let look = Look::IconEntry(icons::message_action(action.action));
                Some(confirm(view, look, ctx.intents, t))
            }
            ActionEffect::Send(_) | ActionEffect::Copy(_) => None,
        }))
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            zones.press_outside(event, window, cx);
            intents.send(Intent::MessageMenu(MessageMenuIntent::Close));
        });
    let (at, corner) = ctx.menu.get();
    menu_at(body, at, corner)
}

/// Entry of the menu for an action of the message.
fn action_entry(id: MessageId, action: &MessageActionView, ctx: &Painter<'_>) -> Stateful<Div> {
    let id = format!("message-menu-{id}-{:?}", action.action);
    let icon = icons::message_action(action.action);
    let ink = ctx.theme.color.text;
    entry(id, icon, action.label.clone(), ink, ctx).on_click(choose(action, ctx.intents))
}

/// "Copier", first in the menu while text is selected in the thread (F560):
/// what is highlighted, and the menu closes. The selection stays.
fn copy_selection(ctx: &Painter<'_>) -> Option<Stateful<Div>> {
    let copied = ctx.text.copied()?;
    let label = ActionLabel::Copy.text(ctx.lang).to_owned();
    let ink = ctx.theme.color.text;
    let choice = copy_and_close(copied, ctx.intents);
    let entry = entry("message-menu-copy".to_owned(), icons::COPY, label, ink, ctx);
    Some(entry.on_click(move |_, _, cx| {
        cx.stop_propagation();
        choice(cx);
    }))
}

/// Entry of the menu: icon and text.
fn entry(
    id: String,
    icon: &'static str,
    label: String,
    ink: Hsla,
    ctx: &Painter<'_>,
) -> Stateful<Div> {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .text_color(ink)
        .hover(move |style| style.bg(hover))
        .child(
            svg()
                .path(icon)
                .size(t.size.icon)
                .flex_none()
                .text_color(ink),
        )
        .child(SharedString::from(label))
}

/// Icon button of the bar, with its tooltip.
fn button(id: String, icon: &'static str, tooltip: String, ctx: &Painter<'_>) -> Stateful<Div> {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .p(t.space.xs)
        .rounded(t.radius.sm)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            svg()
                .path(icon)
                .size(t.size.icon)
                .text_color(t.color.secondary),
        )
        .tooltip(Tooltip::text(tooltip))
}

/// Click on an action: its action goes to the model, or for "Copier le
/// texte" the text goes to the clipboard and the menu closes (F227). The
/// click stops here.
fn choose(
    action: &MessageActionView,
    intents: &Intents,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (effect, intents) = (action.effect.clone(), intents.clone());
    move |_, _, cx| {
        cx.stop_propagation();
        match &effect {
            ActionEffect::Send(intent) => intents.send(intent.clone()),
            ActionEffect::Copy(text) => copy_and_close(text.clone(), &intents)(cx),
            // Drawn by its own button (F570).
            ActionEffect::Confirm(_) => {}
        }
    }
}

/// Puts `text` on the clipboard, then closes the menu.
fn copy_and_close(text: String, intents: &Intents) -> impl Fn(&mut App) + 'static {
    let intents = intents.clone();
    move |cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        intents.send(Intent::MessageMenu(MessageMenuIntent::Close));
    }
}

/// "…", on the press: opens the menu from the button. With a menu open,
/// the press never gets here: the menu stops it in the capture phase and
/// only closes (so "…" of the same message closes its menu).
fn open_from_more(
    message: &MessageView,
    ctx: &Painter<'_>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let (anchor, intents, id) = (ctx.menu.clone(), ctx.intents.clone(), message.id);
    move |event, _, cx| {
        cx.stop_propagation();
        anchor.set(event.position, Opener::More);
        intents.send(Intent::MessageMenu(MessageMenuIntent::Open(id)));
    }
}
