//! Card of a member (F306 to F311), floating near the click where the
//! model placed it; a press anywhere else is reported to the model, which
//! closes it (F587). Everything
//! drawn comes from [`MemberCardView`]: no right is decided here.

use disvoice_client_core::app::{
    CardAdminView, CardButtonView, CardDirectView, CardEdge, CardLinkView, CardPlacement,
    CardStepView, ConfirmView, Field, Intent, MemberCardView, PillView,
};
use disvoice_client_core::i18n::MemberCardLabel;
use gpui::{
    AnyElement, App, Corner, Div, InteractiveElement as _, IntoElement as _, MouseButton,
    MouseDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    anchored, deferred, div, point, px, svg,
};

use super::controls::{chip, danger_chip};
use super::participants::tint;
use super::role_pill::role_pill;
use super::slider::slider;
use super::widgets::{
    AvatarSize, ButtonKind, Face, Ground, Look, TIP_LAYER, avatar, button, caption, confirm,
    inline_name, raised, status_avatar,
};
use super::{Ctx, Pen, link_warning, moderation};
use crate::icons;
use crate::keys::MEMBER_CARD;
use crate::site_icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// The card, painted over the page where [`CardEdge`] says.
pub(crate) fn render(card: &MemberCardView, ctx: &Ctx, cx: &App) -> AnyElement {
    floating("member-card", card.placement, content(card, ctx, cx), ctx)
}

/// `content` in a card near the click that opened it. A press outside it is
/// reported to the model, and only reaches what it falls on if that is the
/// title bar (F306, F556).
pub(super) fn floating(
    id: &'static str,
    placed: CardPlacement,
    content: Div,
    ctx: &Ctx,
) -> AnyElement {
    let (at, corner) = match placed.edge {
        CardEdge::Top(top) => (top, Corner::TopLeft),
        CardEdge::Bottom(bottom) => (bottom, Corner::BottomLeft),
    };
    let position = point(px(points(placed.left)), px(points(at)));
    let (intents, zones) = (ctx.intents.clone(), ctx.title_zones.clone());
    let body = div()
        .id(id)
        .key_context(MEMBER_CARD)
        .w(px(points(placed.width)))
        .max_h(px(points(placed.max_height)))
        .overflow_y_scroll()
        .child(content);
    let floating = raised(ctx.theme)
        .occlude()
        // The click that closes the card does nothing else (F306): another
        // member's card opens with a second click. On the title bar, it does
        // what it does without the card (F556).
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            if event.button == MouseButton::Left {
                zones.press_outside(event, window, cx);
                intents.send(Intent::DismissOutside);
            }
        })
        .child(body);
    deferred(anchored().position(position).anchor(corner).child(floating))
        .with_priority(TIP_LAYER)
        .into_any_element()
}

/// Inside of the card, top to bottom (F307).
fn content(card: &MemberCardView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .p(t.space.x2l)
        .text_color(t.color.text)
        .child(header(card, ctx, cx))
        .children(card.remove_photo.as_ref().map(|remove| {
            let photo = caption(MemberCardLabel::Photo.text(ctx.lang), t);
            with_trash(photo, Some(remove), ctx)
        }))
        .children(card.tagline.as_ref().map(|tagline| {
            let text = div()
                .flex_1()
                .min_w_0()
                .text_size(t.text.md)
                .whitespace_normal()
                .child(SharedString::from(tagline.clone()));
            with_trash(text, card.remove_tagline.as_ref(), ctx)
        }))
        .children((!card.links.is_empty()).then(|| links(&card.links, ctx)))
        .children((!card.roles.is_empty()).then(|| roles(&card.roles, ctx)))
        .children((!card.facts.is_empty()).then(|| facts(&card.facts, t)))
        .children(card.loading.as_ref().map(|text| caption(text.clone(), t)))
        .children(card.mic_lock.as_ref().map(|(text, tone)| {
            div()
                .text_size(t.text.sm)
                .text_color(tint(*tone, t))
                .child(SharedString::from(text.clone()))
        }))
        .children(direct_actions(card, ctx))
        .children(
            card.volume
                .as_ref()
                .map(|volume| slider(volume, "card-volume", ctx.intents, t)),
        )
        .children(
            card.edit_mine.as_ref().map(|edit| {
                div().child(action_button("card-edit", edit, ButtonKind::Primary, ctx))
            }),
        )
        .children(
            card.voice
                .as_ref()
                .map(|voice| moderation::render(voice, ctx)),
        )
        .children(card.admin.as_ref().map(|admin| admin_actions(admin, ctx)))
        .children(card.step.as_ref().map(|step| step_view(step, ctx)))
}

/// `content`, with the trash of what it shows at the end of its row (F570).
fn with_trash(content: Div, remove: Option<&ConfirmView>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(content)
        .children(remove.map(|view| confirm(view, Look::Trash, ctx.intents, t)))
}

/// Picture or initials (F300, F311), nickname with its pencil (F283), status
/// and the cross.
fn header(card: &MemberCardView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let face = Face::new(&card.monogram, card.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    let picture = match card.status {
        Some(status) => status_avatar(face, status, size, ctx.pictures, t),
        None => avatar(face, size, ctx.pictures, t),
    };
    let name = div()
        .text_size(t.text.xl)
        .font_weight(t.weight.semibold)
        .truncate()
        .child(SharedString::from(card.nickname.text.clone()));
    let nickname = inline_name(
        name,
        &card.nickname,
        ctx.input(Field::Rename, cx),
        Ground::Floating,
        ctx.intents,
        t,
    );
    let close = cross("card-close", &card.close.label, &card.close.intent, ctx);
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(picture)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(nickname)
                .child(caption(card.status_label.clone(), t)),
        )
        .child(close)
}

/// The cross of a card.
pub(super) fn cross(
    id: impl Into<gpui::ElementId>,
    label: &str,
    close: &Intent,
    ctx: &Ctx,
) -> gpui::Stateful<Div> {
    let t = ctx.theme;
    div()
        .id(id.into())
        .flex_none()
        .cursor_pointer()
        .child(
            svg()
                .path(crate::icons::WINDOW_CLOSE)
                .size(t.size.icon)
                .text_color(t.color.secondary),
        )
        .tooltip(Tooltip::text(label.to_owned()))
        .on_click(ctx.intents.on_click(close.clone()))
}

/// Each link: icon of its site and handle; the click asks first (F295).
fn links(links: &[CardLinkView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hover = t.opacity.hover;
    let rows = links.iter().enumerate().map(|(rank, link)| {
        let open_row = div().min_w_0().child(
            div()
                .id(SharedString::from(format!("card-link-{rank}")))
                .flex()
                .items_center()
                .gap(t.space.sm)
                .cursor_pointer()
                .text_color(t.color.secondary)
                .hover(move |style| style.opacity(hover))
                .child(
                    svg()
                        .path(site_icons::site(link.site))
                        .size(t.size.icon)
                        .text_color(t.color.secondary),
                )
                .child(SharedString::from(link.handle.clone()))
                .tooltip(Tooltip::text(link.site_name.clone()))
                .on_click(ctx.intents.on_click(link.open.clone())),
        );
        with_trash(open_row, link.remove.as_ref(), ctx).text_size(t.text.sm)
    });
    div().flex().flex_col().gap(t.space.sm).children(rows)
}

/// Their roles, side by side then under one another (F310).
fn roles(roles: &[PillView], ctx: &Ctx) -> Div {
    let pills = roles.iter();
    let pills = pills.map(|pill| role_pill(&format!("card-{}", pill.id), pill, Pen::from(ctx)));
    row(ctx.theme).children(pills)
}

/// "Member since…", number of messages.
fn facts(facts: &[String], t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .children(facts.iter().map(|fact| caption(fact.clone(), t)))
}

/// Kick, ban (F310).
fn admin_actions(admin: &CardAdminView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let actions = admin.buttons.iter().enumerate().map(|(index, action)| {
        let id = SharedString::from(format!("card-admin-{index}"));
        let on_click = ctx.intents.on_click(action.intent.clone());
        chip(id, action.label.clone(), false, Some(on_click), t).into_any_element()
    });
    let kick = admin.kick.as_ref();
    let kick = kick.map(|view| confirm(view, Look::Icon(icons::KICK), ctx.intents, t));
    let actions = kick.map(Div::into_any_element).into_iter().chain(actions);
    moderation::titled(&admin.title, actions, t)
}

/// Step in progress, in a frame under the rest.
fn step_view(step: &CardStepView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let frame = div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .text_size(t.text.sm);
    match step {
        CardStepView::Link(warning) => frame.children(link_warning::content(warning, ctx)),
        CardStepView::Confirm {
            question,
            confirm,
            cancel,
        } => frame
            .child(SharedString::from(question.clone()))
            .child(danger_row(confirm, cancel, ctx)),
        CardStepView::Ban {
            question,
            choices,
            cancel,
        } => frame
            .child(SharedString::from(question.clone()))
            .child(ban_choices(choices, cancel, ctx)),
    }
}

/// "Ban", in red, and "Cancel".
fn danger_row(confirm: &CardButtonView, cancel: &CardButtonView, ctx: &Ctx) -> Div {
    let confirmed = ctx.intents.on_click(confirm.intent.clone());
    row(ctx.theme)
        .child(danger_chip(
            "card-confirm",
            confirm.label.clone(),
            confirmed,
            ctx.theme,
        ))
        .child(back(cancel, ctx))
}

/// One button per ban duration, then "Cancel".
fn ban_choices(choices: &[CardButtonView], cancel: &CardButtonView, ctx: &Ctx) -> Div {
    row(ctx.theme)
        .children(choices.iter().enumerate().map(|(index, choice)| {
            action_button(("card-ban", index), choice, ButtonKind::Danger, ctx)
        }))
        .child(back(cancel, ctx))
}

fn back(cancel: &CardButtonView, ctx: &Ctx) -> gpui::Stateful<Div> {
    action_button("card-back", cancel, ButtonKind::Secondary, ctx)
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    action: &CardButtonView,
    kind: ButtonKind,
    ctx: &Ctx,
) -> gpui::Stateful<Div> {
    let handler = ctx.intents.on_click(action.intent.clone());
    button(id, action.label.clone(), kind, Some(handler), ctx.theme)
}

/// "Send a direct message" and « Bloquer » or « Débloquer », on
/// another's card (F335, F378).
fn direct_actions(card: &MemberCardView, ctx: &Ctx) -> Vec<Div> {
    let direct = card
        .direct
        .as_ref()
        .map(|direct| direct_button(direct, ctx));
    let block = card.block.as_ref().map(|block| {
        div().child(action_button(
            "card-block",
            block,
            ButtonKind::Secondary,
            ctx,
        ))
    });
    direct.into_iter().chain(block).collect()
}

/// "Send a direct message", greyed with its reason under it (F332,
/// F339, F378).
fn direct_button(direct: &CardDirectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let handler = direct
        .intent
        .as_ref()
        .map(|intent| ctx.intents.on_click(intent.clone()));
    let label = direct.label.clone();
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(button(
            "card-direct",
            label,
            ButtonKind::Primary,
            handler,
            t,
        ))
        .children(direct.why.as_ref().map(|why| caption(why.clone(), t)))
}

fn row(t: &Theme) -> Div {
    div().flex().flex_wrap().gap(t.space.sm)
}

/// Whole points of the model, as GPUI lengths: window sizes stay far
/// below the 2^24 points an `f32` holds exactly.
fn points(value: u32) -> f32 {
    value as f32
}
