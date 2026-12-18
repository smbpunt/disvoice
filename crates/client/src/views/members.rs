//! Online members of the right column (F183): under "En ligne ·
//! {n}", each with their initials, the badge of their status (F285),
//! nickname and "En vocal · {salon}" if they are in it.
//! Offline members are not shown: the protocol does not give them.
//! A click on a member opens their profile (F24).

use disvoice_client_core::app::{Intent, MemberView, MembersView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::widgets::{caption, status_avatar};
use crate::theme::Theme;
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
        .child(face(member, t))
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
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_click(Intent::OpenUser(member.user)))
}

/// Avatar of a member, with the badge of their status (F285).
fn face(member: &MemberView, t: &Theme) -> Div {
    let size = t.size.avatar_md;
    status_avatar(&member.monogram, member.status, size, t.text.caption, t)
}
