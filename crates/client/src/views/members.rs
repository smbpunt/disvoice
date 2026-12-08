//! Colonne des membres en ligne (F183) : « En ligne · {n} », puis chacun
//! avec ses initiales, son pseudo et « En vocal · {salon} » s'il y est.
//! Les membres hors ligne ne sont pas montrés : le protocole ne les donne
//! pas. Un clic sur un membre ouvre sa fiche (F24).

use disvoice_client_core::app::{Intent, MemberView, MembersView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::widgets::{avatar, caption, panel, section_label, status_dot};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Colonne de droite d'un serveur synchronisé.
pub(crate) fn render(members: &MembersView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    panel(t)
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .w(t.size.members_column)
        .h_full()
        .flex_shrink_0()
        .p(t.space.x2l)
        .child(
            section_label(&members.title, t)
                .px(t.space.md)
                .py(t.space.sm),
        )
        .child(
            div()
                .id("members")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(members.members.iter().map(|member| row(member, ctx))),
        )
}

/// Un membre : avatar avec sa pastille d'en ligne, pseudo, salon vocal ;
/// un clic ouvre sa fiche (F24).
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

/// Avatar d'un membre, avec sa pastille d'en ligne.
fn face(member: &MemberView, t: &Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .child(avatar(
            &member.monogram,
            t.size.avatar_md,
            t.text.caption,
            t,
        ))
        .child(
            status_dot(t.color.online, t)
                .absolute()
                .right_0()
                .bottom_0(),
        )
}
