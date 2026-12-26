//! Online members of the right column (F183): under "En ligne ·
//! {n}", each with their initials, the badge of their status (F285),
//! nickname and "En vocal · {salon}" if they are in it.
//! Offline members are not shown: the protocol does not give them.
//! A click on a member opens their profile (F24).

use disvoice_client_core::app::{DirectIntent, Intent, MemberView, MembersView, ParticipantIntent};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::widgets::{AvatarSize, Face, caption, menu_at, raised, status_avatar};
use crate::tooltip::Tooltip;

/// Online members, under the title of the right column
/// ([`side_panel`](super::side_panel)).
pub(crate) fn list(members: &MembersView, ctx: &Ctx) -> impl IntoElement {
    div()
        .id("members")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&ctx.scrolls.of("members"))
        .children(members.members.iter().map(|member| row(member, ctx)))
}

/// A member: avatar with their status badge, nickname, voice channel;
/// a click opens their profile (F24).
fn row(member: &MemberView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("member-{}", member.user)))
        .flex()
        .items_center()
        .gap(t.space.lg)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(face(member, ctx))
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
                        .child(SharedString::from(member.name.clone())),
                )
                .children(
                    member
                        .activity
                        .clone()
                        .map(|activity| caption(activity, t).truncate()),
                ),
        )
        .children(
            member
                .menu
                .as_ref()
                .and_then(|menu| menu.remove.as_ref())
                .map(|remove| menu(member, remove, ctx)),
        )
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(member.card))
        .when_some(member.menu.as_ref(), |row, menu| {
            row.on_mouse_down(
                MouseButton::Right,
                ctx.chat_list.menu_anchor().on_right_click_sending(
                    menu.open.clone(),
                    menu.remove.is_some(),
                    ctx.intents,
                ),
            )
        })
}

/// The menu of a participant of a group, opened by a right click: «
/// Retirer du groupe », in red (F380). A press outside closes it, a left
/// press does nothing else.
fn menu(member: &MemberView, (label, intent): &(String, Intent), ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let intents = ctx.intents.clone();
    let body = raised(t)
        .w(t.size.message_menu)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .font_family(t.font.ui)
        .text_size(t.text.md)
        .child(
            div()
                .id(SharedString::from(format!("member-remove-{}", member.user)))
                .px(t.space.lg)
                .py(t.space.sm)
                .rounded(t.radius.md)
                .cursor_pointer()
                .text_color(t.color.danger_text)
                .hover(move |style| style.bg(hover))
                .child(SharedString::from(label.clone()))
                .on_click(ctx.intents.on_click_here(intent.clone())),
        )
        .on_mouse_down_out(move |event: &MouseDownEvent, _, cx| {
            if event.button == MouseButton::Left {
                cx.stop_propagation();
            }
            intents.send(Intent::Direct(DirectIntent::Participant(
                ParticipantIntent::CloseMenu,
            )));
        });
    let (at, corner) = ctx.chat_list.menu_anchor().get();
    menu_at(body, at, corner)
}

/// Avatar of a member, with the badge of their status (F285): their
/// picture, or their initials (F300).
fn face(member: &MemberView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&member.monogram, member.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    status_avatar(face, member.status, size, ctx.pictures, t)
}
