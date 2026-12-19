//! Panel at the bottom of the channels column: my avatar, which opens the
//! status menu (F284), my nickname, my
//! role and "En vocal · {salon}" on the displayed server (F180), microphone and
//! headset as icons (F21, F139), adjustable here outside a call, and the gear
//! of the settings page (F61). Voice and screen share are in
//! the call bar (F166, F182).

use disvoice_client_core::app::{AppView, Intent, ProfileIntent, ServerView};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{mute_buttons, small_settings_gear};
use super::status_menu;
use super::widgets::{AvatarSize, Face, avatar, caption};
use crate::tooltip::Tooltip;

/// Full panel; `server` is the displayed server, whose nickname and
/// role are shown.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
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
        .child(identity_row(server, view, ctx))
        .children(status_menu::render(&server.status_menu, ctx))
}

/// My avatar: a click opens or closes the status menu (F284).
fn my_avatar(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let face = Face::new(&server.me_monogram, server.me_photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    avatar(face, size, ctx.pictures, t)
        .id("status-avatar")
        .cursor_pointer()
        .tooltip(Tooltip::text(server.status_menu.tooltip.clone()))
        .on_click(
            ctx.intents
                .on_click(Intent::Profile(ProfileIntent::ToggleStatusMenu)),
        )
}

/// Avatar, nickname, role and voice channel on the displayed server, microphone
/// and headset buttons (F21, F139) when `client-core` puts them there (outside a call,
/// F180): otherwise, they are in the call bar.
fn identity_row(server: &ServerView, view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(my_avatar(server, ctx))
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
                        .child(SharedString::from(server.me.clone())),
                )
                .child(caption(server.role.clone(), t).truncate())
                .children(
                    server
                        .my_voice
                        .clone()
                        .map(|place| caption(place, t).text_color(t.color.online_text).truncate()),
                ),
        )
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .children(
                    server
                        .mute_in_panel
                        .then(|| mute_buttons("panel", &view.controls, ctx)),
                )
                .child(small_settings_gear("settings", ctx)),
        )
}
