//! Common components (F158, F160): translucent panel, buttons, link,
//! badges, server tile (`tile`), avatar (`avatar`), two-tone title, caption and
//! error text. They carry all the style, taken from the theme; the
//! views assemble them.

use disvoice_client_core::app::{ChannelKindView, ConnectionBadge, Status};
use gpui::{
    App, ClickEvent, Corner, Deferred, Div, ElementId, Hsla, InteractiveElement as _,
    MouseDownEvent, ParentElement as _, Pixels, Point, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, svg,
};

use crate::theme::Theme;
use crate::tooltip::Tooltip;

mod avatar;
mod confirm;
mod edge_scroll;
mod inline_name;
mod one_line;
mod press;
mod ring;
mod sliding_line;
mod tile;

#[cfg(feature = "measure")]
pub(crate) use avatar::photo_ready;
pub(crate) use avatar::{AvatarSize, Face, avatar, status_avatar};
pub(crate) use confirm::{Look, confirm};
pub(crate) use edge_scroll::EdgeScroll;
pub(crate) use inline_name::{Ground, inline_name};
pub(crate) use one_line::one_line;
pub(crate) use ring::{speaking_frame, speaking_halo, speaking_ring};
pub(crate) use sliding_line::{PointedRow, Pointer, SlidingLine};
pub(crate) use tile::{server_tile, tile_size};

/// Appearance of a button.
#[derive(Clone, Copy)]
pub(crate) enum ButtonKind {
    /// Primary action: solid button.
    Primary,
    /// Secondary action: discreet button.
    Secondary,
    /// Action that deletes or bans.
    Danger,
    /// "Leave" of the call.
    Leave,
}

/// Text button; inactive (muted) without a click handler.
pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, text, border) = match kind {
        ButtonKind::Primary => (c.solid, c.on_solid, c.solid),
        ButtonKind::Secondary => (c.field, c.text, c.border_strong),
        ButtonKind::Danger => (c.danger, c.on_danger, c.danger),
        ButtonKind::Leave => (c.leave, c.on_leave, c.leave_border),
    };
    let base = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(t.text.md)
        .font_weight(t.weight.medium)
        .child(label.into());
    clickable(base, on_click, t)
}

/// Click, cursor and hover of a button; inactive without a handler.
pub(crate) fn clickable(
    base: Stateful<Div>,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let (hover, disabled) = (t.opacity.hover, t.opacity.disabled);
    match on_click {
        Some(handler) => base
            .cursor_pointer()
            .hover(move |style| style.opacity(hover))
            .on_click(handler),
        None => base.opacity(disabled),
    }
}

/// Square icon button (microphone, headset); `alert` gives it
/// the color of the alerts (muted),
/// inactive without a handler.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    alert: bool,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, ink) = if alert {
        (c.alert, c.on_alert)
    } else {
        (c.field, c.text)
    };
    let base = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(if alert { c.alert } else { c.border_strong })
        .bg(background)
        .child(svg().path(icon).size(t.size.icon).text_color(ink));
    clickable(base, on_click, t)
}

/// Background under a link.
#[derive(Clone, Copy)]
pub(crate) enum LinkGround {
    /// Background, panel, card: light backgrounds in light, dark in dark.
    Panel,
    /// Solid error banner.
    Alert,
}

/// Color of a link at rest and on hover, on its background: on a solid
/// background, the link keeps the ink of that background.
pub(crate) fn link_colors(ground: LinkGround, t: &Theme) -> (Hsla, Hsla) {
    match ground {
        LinkGround::Panel => (t.color.secondary, t.color.accent_text),
        LinkGround::Alert => (t.color.on_alert, t.color.on_alert),
    }
}

/// Discreet link (actions on a message, remove a server).
pub(crate) fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    link_on(id, label, on_click, LinkGround::Panel, t)
}

/// Link laid on `ground`.
pub(crate) fn link_on(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ground: LinkGround,
    t: &Theme,
) -> Stateful<Div> {
    let (rest, hover) = link_colors(ground, t);
    div()
        .id(id.into())
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .text_color(rest)
        .underline()
        .cursor_pointer()
        .hover(move |style| style.text_color(hover))
        .child(label.into())
        .on_click(on_click)
}

/// Translucent panel, rounded, edged with a thin stroke, that floats above
/// the background (F158).
pub(crate) fn panel(t: &Theme) -> Div {
    div()
        .rounded(t.radius.panel)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.panel)
        .shadow(t.shadow.panel.clone())
}

/// Element that floats above the panels: menu, modal window.
pub(crate) fn raised(t: &Theme) -> Div {
    div()
        .rounded(t.radius.panel)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.raised)
        .shadow(t.shadow.floating.clone())
}

/// Card laid in a page (card of a server, figure of the recap).
pub(crate) fn card_surface(t: &Theme) -> Div {
    div()
        .rounded(t.radius.card)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.card)
        .shadow(t.shadow.card.clone())
}

/// Counter badge (unread).
pub(crate) fn unread_pill(count: &str, t: &Theme) -> Div {
    pill(t.color.solid, t.color.on_solid, t).child(SharedString::from(count.to_owned()))
}

/// Unread of a direct message (F324): always personal, in the colour of
/// the mentions, without the `@`.
pub(crate) fn direct_pill(count: &str, t: &Theme) -> Div {
    pill(t.color.mention, t.color.on_mention, t).child(SharedString::from(count.to_owned()))
}

/// Unread mentions badge (F115), distinct from the unread.
pub(crate) fn mention_pill(count: &str, t: &Theme) -> Div {
    pill(t.color.mention, t.color.on_mention, t).child(SharedString::from(format!("@{count}")))
}

fn pill(background: Hsla, text: Hsla, t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(t.size.pill)
        .h(t.size.pill)
        .px(t.space.sm)
        .rounded_full()
        .bg(background)
        .text_color(text)
        .text_size(t.text.xs)
        .font_weight(t.weight.semibold)
}

/// Round status badge, edged with the color of what it covers.
pub(crate) fn status_dot(color: Hsla, t: &Theme) -> Div {
    div()
        .size(t.size.dot)
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(t.color.background)
        .bg(color)
}

/// Color of the connection status badge.
pub(crate) fn badge_color(badge: ConnectionBadge, t: &Theme) -> Hsla {
    match badge {
        ConnectionBadge::Online => t.color.online,
        ConnectionBadge::Connecting | ConnectionBadge::Reconnecting => t.color.pending,
        ConnectionBadge::Offline => t.color.alert,
    }
}

/// Badge of a status (F285): green, amber, red; "Invisible", which only I
/// see on myself, is a hollow grey ring.
pub(crate) fn status_badge(status: Status, t: &Theme) -> Div {
    match status {
        Status::Online | Status::Unknown => status_dot(t.color.online, t),
        Status::Away => status_dot(t.color.pending, t),
        Status::DoNotDisturb => status_dot(t.color.danger, t),
        Status::Invisible => status_dot(t.color.background, t).border_color(t.color.muted),
    }
}

/// Box of a title, in the font the theme gives to titles (F495): pages,
/// windows, folders, channel of the call. Names of people, of servers and of
/// cards are not titles.
pub(crate) fn title_text(size: Pixels, t: &Theme) -> Div {
    div()
        .text_size(size)
        .font_family(t.font.title.family)
        .font_weight(t.font.title.weight)
}

/// Two-tone title (F158): the first sentence in the text
/// color, the second muted.
pub(crate) fn two_tone(
    first: impl Into<SharedString>,
    second: impl Into<SharedString>,
    size: Pixels,
    t: &Theme,
) -> Div {
    title_text(size, t)
        .flex()
        .flex_col()
        .text_color(t.color.text)
        .child(first.into())
        .child(div().text_color(t.color.muted).child(second.into()))
}

/// Title of a page or section.
pub(crate) fn heading(text: impl Into<SharedString>, t: &Theme) -> Div {
    title_text(t.text.title, t)
        .text_color(t.color.text)
        .child(text.into())
}

/// Error text under a field or at the top of a window.
pub(crate) fn error_text(text: Option<&String>, t: &Theme) -> Option<Div> {
    text.map(|text| {
        div()
            .text_size(t.text.caption)
            .text_color(t.color.alert_text)
            .child(SharedString::from(text.clone()))
    })
}

/// Sign before the name of a channel: `#` for text, a note for
/// voice.
pub(crate) fn channel_sign(kind: ChannelKindView) -> &'static str {
    match kind {
        ChannelKindView::Text => "#",
        ChannelKindView::Voice => "\u{266a}",
    }
}

/// Small muted caption (field labels, category titles).
pub(crate) fn caption(text: impl Into<SharedString>, t: &Theme) -> Div {
    captioned(div(), t).child(text.into())
}

/// Style of a [`caption`], for a text already in its box.
pub(crate) fn captioned(text: Div, t: &Theme) -> Div {
    text.text_size(t.text.caption).text_color(t.color.muted)
}

/// Who watches a share, for the one who shares and the admins (F460): cut where
/// there is no room, whole in its tooltip.
pub(crate) fn watchers(id: impl Into<ElementId>, text: String, t: &Theme) -> Stateful<Div> {
    caption(text.clone(), t)
        .id(id)
        .truncate()
        .tooltip(Tooltip::text(text))
}

/// Text in capitals, in the font of the section titles (F495): label of a
/// field, state of a group of settings. It wraps when room is short.
pub(crate) fn capitals(text: &str, t: &Theme) -> Div {
    section_font(caption(text.to_uppercase(), t), t)
}

/// Section title in capitals (categories, settings groups), on one line: what
/// is too long ends with an ellipsis (F495).
pub(crate) fn section_label(text: &str, t: &Theme) -> Div {
    section_font(captioned(one_line(text.to_uppercase()), t), t)
}

fn section_font(text: Div, t: &Theme) -> Div {
    text.font_family(t.font.section.family)
        .font_weight(t.font.section.weight)
}

/// Clickable card: hand on hover and stronger border.
pub(crate) fn clickable_card(id: SharedString, t: &Theme) -> Stateful<Div> {
    let hover = t.color.border_strong;
    card_surface(t)
        .id(id)
        .cursor_pointer()
        .hover(move |style| style.border_color(hover))
}

/// Paint order of the dropdown menus, above the rest of the page.
const MENU_LAYER: usize = 1;
/// Paint order of the reaction tooltips (F208), above the
/// menus.
pub(crate) const TIP_LAYER: usize = 2;

/// Press that leaves the focus where it is (toolbar, emoji
/// picker): `.on_mouse_down(MouseButton::Left, keep_focus)`.
pub(crate) fn keep_focus(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

/// Dropdown menu (server menu, folder menu): painted after the
/// page (`deferred`), at the place given by the layout, and which
/// stops the clicks meant for what it covers.
pub(crate) fn floating_menu(menu: Div) -> Deferred {
    deferred(menu.occlude()).with_priority(MENU_LAYER)
}

/// Menu opened at a point of the window (menu of a message, F226): `corner`
/// of the menu on the point, turned to the other side when it would leave
/// the window, then pushed back inside it; painted after the page, and
/// stops the clicks meant for what it covers.
pub(crate) fn menu_at(menu: Div, at: Point<Pixels>, corner: Corner) -> Deferred {
    deferred(anchored().position(at).anchor(corner).child(menu.occlude())).with_priority(MENU_LAYER)
}
