//! « Amis en ligne » of the home (F372 to F375): one group per server,
//! its members with their picture or initials, their status badge and,
//! in voice, « en vocal dans {salon} », then « Voir tout ({n}) ». The
//! model lists and sorts; this view draws and sends the clicks.

use disvoice_client_core::app::{
    FriendView, FriendsIntent, FriendsServerView, FriendsView, Intent,
};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::super::Ctx;
use super::super::widgets::{
    AvatarSize, Face, card_surface, heading, link, section_label, status_avatar,
};

/// The section.
pub(crate) fn render(view: &FriendsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(heading(view.title.clone(), t))
        .child(
            card_surface(t)
                .flex()
                .flex_col()
                .gap(t.space.x2l)
                .p(t.space.x3l)
                .children(view.servers.iter().map(|server| group(server, ctx))),
        )
}

/// The members of one server, under its name.
fn group(server: &FriendsServerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let see_all = server.see_all.as_ref().map(|label| {
        let intent = Intent::Friends(FriendsIntent::ShowAll(server.server));
        link(
            SharedString::from(format!("friends-all-{}", server.server)),
            label.clone(),
            ctx.intents.on_click(intent),
            t,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(&server.name, t))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.md)
                .children(server.friends.iter().map(|friend| row(server, friend, ctx))),
        )
        .children(see_all.map(|link| div().flex().child(link)))
}

/// A member: a click opens our direct message, or their card (F375).
fn row(server: &FriendsServerView, friend: &FriendView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let face = Face::new(&friend.monogram, friend.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    div()
        .id(SharedString::from(format!(
            "friend-{}-{}",
            server.server, friend.user
        )))
        .flex()
        .items_center()
        .gap(t.space.lg)
        .min_w(t.size.home_card / 2.0)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(status_avatar(face, friend.status, size, ctx.pictures, t))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(t.text.md)
                        .font_weight(t.weight.medium)
                        .text_color(t.color.text)
                        .child(SharedString::from(friend.name.clone())),
                )
                .children(friend.voice.as_ref().map(|voice| {
                    link(
                        SharedString::from(format!(
                            "friend-voice-{}-{}",
                            server.server, friend.user
                        )),
                        voice.text.clone(),
                        ctx.intents.on_click_here(voice.join.clone()),
                        t,
                    )
                    .truncate()
                })),
        )
        .on_click(ctx.intents.on_open_friend(friend))
}
