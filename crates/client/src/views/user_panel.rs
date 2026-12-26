//! Panel at the bottom of the channels column: my avatar, which opens the
//! status menu (F284), my nickname, my
//! role and "En vocal · {salon}" on the displayed server (F180), microphone and
//! headset as icons (F21, F139), adjustable here outside a call, and the gear
//! of the settings page (F61). Voice and screen share are in
//! the call bar (F166, F182).

use disvoice_client_core::app::{Intent, ProfileIntent};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{mute_buttons, small_settings_gear};
use super::status_menu;
use super::widgets::{AvatarSize, Face, avatar, caption};
use crate::panels::parts::Me;
use crate::tooltip::Tooltip;

/// Full panel; `me` on the displayed server, whose nickname and
/// role are shown.
pub(crate) fn render(me: &Me, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.md)
        .m(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.card)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.raised)
        .child(identity_row(me, ctx))
        .children(status_menu::render(me.status_menu, ctx))
}

/// My avatar: a click opens or closes the status menu (F284).
fn my_avatar(me: &Me, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let face = Face::new(me.monogram, me.photo);
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    avatar(face, size, ctx.pictures, t)
        .id("status-avatar")
        .cursor_pointer()
        .tooltip(Tooltip::text(me.status_menu.tooltip.clone()))
        .on_click(
            ctx.intents
                .on_click(Intent::Profile(ProfileIntent::ToggleStatusMenu)),
        )
}

/// Avatar, nickname, role and voice channel on the displayed server, microphone
/// and headset buttons (F21, F139) when `client-core` puts them there (outside a call,
/// F180): otherwise, they are in the call bar.
fn identity_row(me: &Me, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(my_avatar(me, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.md)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(me.name.to_owned())),
                )
                .child(caption(me.role.to_owned(), t).truncate())
                .children(me.voice.map(|place| {
                    caption(place.to_owned(), t)
                        .text_color(t.color.online_text)
                        .truncate()
                })),
        )
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .children(
                    me.controls
                        .map(|controls| mute_buttons("panel", controls, ctx)),
                )
                .child(small_settings_gear("settings", ctx)),
        )
}
