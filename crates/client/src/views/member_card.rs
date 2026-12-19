//! Card of a member (F306 to F311), floating near the click where the
//! model placed it; a press anywhere else is reported to the model, which
//! closes it (or keeps it while a nickname is being typed). Everything
//! drawn comes from [`MemberCardView`]: no right is decided here.

use disvoice_client_core::app::{
    CardAdminView, CardButtonView, CardDirectView, CardEdge, CardLinkView, CardStepView, Field,
    Intent, MemberCardView,
};
use gpui::{
    AnyElement, App, ClickEvent, Corner, Div, InteractiveElement as _, IntoElement as _,
    MouseButton, MouseDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, anchored, deferred, div, point, px, svg,
};

use super::controls::{chip, danger_chip};
use super::slider::slider;
use super::widgets::{
    AvatarSize, ButtonKind, Face, TIP_LAYER, avatar, button, caption, raised, status_avatar,
};
use super::{Ctx, moderation};
use crate::site_icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// The card, painted over the page where [`CardEdge`] says. A press
/// outside it is reported to the model and still reaches what it falls
/// on: a click on another member closes this card and opens theirs (F306).
pub(crate) fn render(card: &MemberCardView, ctx: &Ctx, cx: &App) -> AnyElement {
    let placed = card.placement;
    let (at, corner) = match placed.edge {
        CardEdge::Top(top) => (top, Corner::TopLeft),
        CardEdge::Bottom(bottom) => (bottom, Corner::BottomLeft),
    };
    let position = point(px(points(placed.left)), px(points(at)));
    let intents = ctx.intents.clone();
    let body = div()
        .id("member-card")
        .w(px(points(placed.width)))
        .max_h(px(points(placed.max_height)))
        .overflow_y_scroll()
        .child(content(card, ctx, cx));
    let floating = raised(ctx.theme)
        .occlude()
        // The click that closes the card does nothing else (F306): another
        // member's card opens with a second click.
        .on_mouse_down_out(move |event: &MouseDownEvent, _, cx| {
            if event.button == MouseButton::Left {
                cx.stop_propagation();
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
        .child(header(card, ctx))
        .children(card.tagline.as_ref().map(|tagline| {
            div()
                .text_size(t.text.md)
                .whitespace_normal()
                .child(SharedString::from(tagline.clone()))
        }))
        .children((!card.links.is_empty()).then(|| links(&card.links, ctx)))
        .children((!card.facts.is_empty()).then(|| facts(&card.facts, t)))
        .children(card.loading.as_ref().map(|text| caption(text.clone(), t)))
        .children(card.server_muted.as_ref().map(|text| {
            div()
                .text_size(t.text.sm)
                .text_color(t.color.danger_text)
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
        .children(card.step.as_ref().map(|step| step_view(step, ctx, cx)))
}

/// Picture or initials (F300, F311), nickname, status and the cross.
fn header(card: &MemberCardView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&card.monogram, card.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    let picture = match card.status {
        Some(status) => status_avatar(face, status, size, ctx.pictures, t),
        None => avatar(face, size, ctx.pictures, t),
    };
    let close = div()
        .id("card-close")
        .cursor_pointer()
        .child(
            svg()
                .path(crate::icons::WINDOW_CLOSE)
                .size(t.size.icon)
                .text_color(t.color.secondary),
        )
        .tooltip(Tooltip::text(card.close.label.clone()))
        .on_click(ctx.intents.on_click(card.close.intent.clone()));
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
                .child(
                    div()
                        .text_size(t.text.xl)
                        .font_weight(t.weight.semibold)
                        .truncate()
                        .child(SharedString::from(card.nickname.clone())),
                )
                .child(caption(card.status_label.clone(), t)),
        )
        .child(close)
}

/// Each link: icon of its site and handle; the click asks first (F295).
fn links(links: &[CardLinkView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hover = t.opacity.hover;
    let rows = links.iter().enumerate().map(|(rank, link)| {
        let open = div()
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
            .on_click(ctx.intents.on_click(link.open.clone()));
        let remove = link.remove.as_ref().map(|remove| {
            chip(
                SharedString::from(format!("card-unlink-{rank}")),
                remove.label.clone(),
                false,
                Some(ctx.intents.on_click(remove.intent.clone())),
                t,
            )
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(t.space.md)
            .text_size(t.text.sm)
            .child(open)
            .children(remove)
    });
    div().flex().flex_col().gap(t.space.sm).children(rows)
}

/// "Member since…", role, number of messages.
fn facts(facts: &[String], t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .children(facts.iter().map(|fact| caption(fact.clone(), t)))
}

/// Kick, ban, role, nickname, tagline, picture (F310).
fn admin_actions(admin: &CardAdminView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let actions = admin.buttons.iter().enumerate().map(|(index, action)| {
        chip(
            SharedString::from(format!("card-admin-{index}")),
            action.label.clone(),
            false,
            Some(ctx.intents.on_click(action.intent.clone())),
            t,
        )
    });
    moderation::titled(&admin.title, actions, t)
}

/// Step in progress, in a frame under the rest.
fn step_view(step: &CardStepView, ctx: &Ctx, cx: &App) -> Div {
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
        CardStepView::Link {
            question,
            address,
            open,
            cancel,
        } => frame.children(link_warning(question, address, (open, cancel), ctx)),
        CardStepView::Rename {
            placeholder,
            confirm,
            cancel,
            ..
        } => frame
            .child(caption(placeholder.clone(), t))
            .child(ctx.input(Field::MemberNickname, cx))
            .child(confirm_row(confirm, cancel, ctx)),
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

/// "Rename" and "Cancel" of the nickname input (F283).
fn confirm_row(confirm: &CardButtonView, cancel: &CardButtonView, ctx: &Ctx) -> Div {
    row(ctx.theme)
        .child(action_button(
            "card-rename",
            confirm,
            ButtonKind::Primary,
            ctx,
        ))
        .child(back(cancel, ctx))
}

/// "Kick" or "Ban", in red, and "Cancel".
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

/// Question, whole address, "Open" and "Cancel" (F295).
fn link_warning(
    question: &str,
    address: &str,
    (open, cancel): (&CardButtonView, &CardButtonView),
    ctx: &Ctx,
) -> [AnyElement; 3] {
    let t = ctx.theme;
    let address_line = div()
        .font_family(t.font.mono)
        .whitespace_normal()
        .child(SharedString::from(address.to_owned()));
    let buttons = row(t)
        .child(open_link(open, address, ctx))
        .child(back(cancel, ctx));
    [
        SharedString::from(question.to_owned()).into_any_element(),
        address_line.into_any_element(),
        buttons.into_any_element(),
    ]
}

/// One button per ban duration, then "Cancel".
fn ban_choices(choices: &[CardButtonView], cancel: &CardButtonView, ctx: &Ctx) -> Div {
    row(ctx.theme)
        .children(choices.iter().enumerate().map(|(index, choice)| {
            action_button(("card-ban", index), choice, ButtonKind::Danger, ctx)
        }))
        .child(back(cancel, ctx))
}

/// "Open": the address goes to the system browser, then the warning
/// closes (F295).
fn open_link(open: &CardButtonView, address: &str, ctx: &Ctx) -> gpui::Stateful<Div> {
    let (url, intents, done) = (address.to_owned(), ctx.intents.clone(), open.intent.clone());
    let handler = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        cx.open_url(&url);
        intents.send(done.clone());
    };
    button(
        "card-open-link",
        open.label.clone(),
        ButtonKind::Primary,
        Some(handler),
        ctx.theme,
    )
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
