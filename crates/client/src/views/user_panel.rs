//! Panel at the bottom of the channels column: my avatar, my nickname, my
//! role and "En vocal · {salon}" on the displayed server (F180), microphone and
//! headset as icons (F21, F139), adjustable here outside a call, and the gear
//! of the settings page (F61). Voice and screen share are in
//! the call bar (F166, F182).

use disvoice_client_core::app::{AppView, ServerView};
use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{mute_buttons, small_settings_gear};
use super::widgets::{avatar, caption};

/// Full panel; `server` is the displayed server, whose nickname and
/// role are shown.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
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
        .child(avatar(
            &server.me_monogram,
            t.size.avatar_md,
            t.text.caption,
            t,
        ))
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
