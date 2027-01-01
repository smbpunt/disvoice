//! "Membres" tab (F584 to F586, F616) of the administration page: the search, the
//! filter, then the members online, offline and banned. The choice of a ban opens under
//! the row of the member, in the page itself.

use disvoice_client_core::app::{
    ActionView, AdminIntent, AdminMemberIntent, AdminMemberView, AdminMembersView, BanView,
    BannedView, CardTarget, Field, MemberFilterView, MemberGroupView, MemberSearchView,
};
use disvoice_client_core::i18n::{AdminLabel, CommonLabel, Lang, MembersLabel};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::admin_lists::{admin, row};
use super::admin_see_as::eye;
use super::controls::{by_tab, chip, cross, danger_chip, tool_button};
use super::role_pill::role_pill;
use super::select::select_to_add;
use super::widgets::{
    AvatarSize, Face, Ground, Look, avatar, caption, confirm, error_text, inline_name,
};
use super::{Ctx, Pen};
use crate::icons;

/// What a field of the tab shows while it is empty.
pub(crate) fn placeholder(field: Field, lang: Lang) -> Option<&'static str> {
    if field == Field::AdminMemberQuery {
        Some(MembersLabel::Search.text(lang))
    } else if field == Field::BanDuration {
        Some(AdminLabel::DurationHint.text(lang))
    } else {
        None
    }
}

/// The search, then the groups.
pub(crate) fn members_tab(view: &AdminMembersView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let failed = view.failed.as_ref().map(|(why, retry)| {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(t.space.sm)
            .children(error_text(Some(why), t).map(|text| text.whitespace_normal()))
            .child(button("retry-members", retry, ctx))
    });
    let member = |member: &AdminMemberView| member_row(member, ctx, cx);
    let banned = view.banned.as_ref();
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.md)
                .child(search(&view.search, ctx, cx))
                .child(filters(&view.filters, ctx)),
        )
        .children(failed)
        .child(group("online", &view.online, member, ctx))
        .child(group("offline", &view.offline, member, ctx))
        .children(banned.map(|bans| group("banned", bans, |ban| banned_row(ban, ctx), ctx)))
}

/// The search over the three groups: its field, and the cross that empties it.
fn search(view: &MemberSearchView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let clear = view.clear.as_ref().map(|clear| {
        let empty = ctx.intents.on_click(clear.intent.clone());
        cross("clear-member-search", &clear.label, empty, t)
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .child(
            svg()
                .flex_none()
                .path(icons::SEARCH)
                .size(t.size.icon)
                .text_color(t.color.muted),
        )
        .child(
            div()
                .w(t.search.bar_width)
                .child(ctx.input(Field::AdminMemberQuery, cx)),
        )
        .children(clear)
}

/// Everyone, or the visitors alone.
fn filters(view: &[MemberFilterView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let choices = view.iter().enumerate().map(|(rank, filter)| {
        let id = SharedString::from(format!("member-filter-{rank}"));
        let selector = id.to_string();
        let press = ctx.intents.on_click(filter.intent.clone());
        let chip = chip(id, filter.label.clone(), filter.chosen, Some(press), t);
        by_tab(chip.debug_selector(move || selector), t)
    });
    div().flex().gap(t.space.xs).children(choices)
}

/// The title of a group, its rows, then what is awaited or "See more".
fn group<R>(
    id: &'static str,
    view: &MemberGroupView<R>,
    draw: impl Fn(&R) -> Div,
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    let more = view.more.as_ref().map(|more| {
        let id = SharedString::from(format!("more-{id}"));
        div()
            .flex()
            .justify_center()
            .pt(t.space.sm)
            .child(button(id, more, ctx))
    });
    let note = view.note.clone();
    div()
        .flex()
        .flex_col()
        .child(caption(view.title.clone(), t))
        .children(view.rows.iter().map(draw))
        .children(note.map(|note| caption(note, t).pt(t.space.sm)))
        .children(more)
}

/// A member, and their ban under them while it is prepared.
fn member_row(member: &AdminMemberView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let id = member.id.to_string();
    let face = Face::new(&member.monogram, member.photo.as_ref());
    let name = named(member.name.text.clone(), ctx);
    let field = ctx.input(Field::Rename, cx);
    let line = row(ctx)
        .debug_selector(|| "member".into())
        .child(photo(&id, face, Some(member.card), ctx))
        .child(inline_name(
            name,
            &member.name,
            field,
            Ground::Page,
            ctx.intents,
            t,
        ))
        .child(div().flex_1())
        .children(member.seen.clone().map(|seen| aside(seen, ctx)))
        .children(member.me.clone().map(|me| aside(me, ctx)))
        .child(roles(member, ctx))
        .children(commands(&id, member, ctx));
    let ban = member.ban.as_ref().map(|ban| ban_choice(ban, ctx, cx));
    div().flex().flex_col().child(line).children(ban)
}

/// Their roles, each with its cross if it may go, then the "+" that gives one
/// (F616). Where there is no room, the pills wrap.
fn roles(member: &AdminMemberView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let pills = member.roles.iter().map(|pill| {
        let id = format!("{}-{}", member.id, pill.id);
        role_pill(&id, pill, Pen::from(ctx))
    });
    let add = member.add.as_ref().map(|add| {
        select_to_add(add, ctx)
            .debug_selector(|| "add-role".into())
            .flex_none()
    });
    div()
        .debug_selector(|| "roles".into())
        .flex()
        .flex_wrap()
        .justify_end()
        .items_center()
        .min_w_0()
        .max_w(t.size.admin_member_roles)
        .gap(t.space.xs)
        .children(pills)
        .children(add)
}

/// The eye, "Kick" and "Ban", where I may; nothing where I may do none.
fn commands(id: &str, member: &AdminMemberView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let kick = member.kick.as_ref();
    let kick = kick.map(|kick| confirm(kick, Look::Icon(icons::KICK), ctx.intents, t));
    let ban = member.start_ban.as_ref().map(|ban| {
        // Its choice is under the row.
        let ground = match member.ban {
            Some(_) => t.color.selected,
            None => t.color.transparent,
        };
        let id = SharedString::from(format!("member-ban-{id}"));
        tool_button(id, icons::BAN, &ban.label, t)
            .debug_selector(|| "ban".into())
            .border(t.size.border)
            .border_color(t.color.transparent)
            .bg(ground)
            .on_click(ctx.intents.on_click(ban.intent.clone()))
    });
    let see_as = member.see_as.as_ref();
    let see_as = see_as.map(|see_as| eye(&format!("member-{id}"), see_as, ctx));
    if see_as.is_none() && kick.is_none() && ban.is_none() {
        return None;
    }
    let commands = div()
        .debug_selector(|| "commands".into())
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.xs)
        .children(see_as)
        .children(kick)
        .children(ban.map(|ban| by_tab(ban, t)));
    Some(commands)
}

/// Someone banned: until when, and what lifts it.
fn banned_row(ban: &BannedView, ctx: &Ctx) -> Div {
    let id = ban.key.to_hex();
    let face = Face::new(&ban.monogram, ban.photo.as_ref());
    let lift = SharedString::from(format!("lift-ban-{id}"));
    row(ctx)
        .debug_selector(|| "banned".into())
        .child(photo(&id, face, ban.card, ctx))
        .child(named(ban.name.clone(), ctx).min_w_0())
        .child(div().flex_1())
        .child(aside(ban.until.clone(), ctx))
        .child(button(lift, &ban.lift, ctx).debug_selector(|| "lift".into()))
}

/// The picture, or the initials; it opens the card (F587), but for who never
/// came.
fn photo(id: &str, face: Face<'_>, card: Option<CardTarget>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    let drawn = avatar(face, size, ctx.pictures, t);
    let Some(card) = card else {
        return div().flex_none().child(drawn);
    };
    div().flex_none().child(
        div()
            .id(SharedString::from(format!("member-card-{id}")))
            .debug_selector(|| "photo".into())
            .cursor_pointer()
            .on_click(ctx.intents.on_open_card(card))
            .child(drawn),
    )
}

/// A nickname, which ends with an ellipsis where there is no room (F272).
fn named(name: String, ctx: &Ctx) -> Div {
    div()
        .truncate()
        .text_size(ctx.theme.text.md)
        .child(SharedString::from(name))
}

/// What a row says before its commands.
fn aside(text: String, ctx: &Ctx) -> Div {
    caption(text, ctx.theme)
        .debug_selector(|| "aside".into())
        .flex_none()
}

fn button(id: impl Into<SharedString>, action: &ActionView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let on_click = ctx.intents.on_click(action.intent.clone());
    let chip = chip(id.into(), action.label.clone(), false, Some(on_click), t);
    by_tab(chip.flex_none(), t)
}

/// How long, then "Annuler" and "Bannir" (F41, F585).
fn ban_choice(ban: &BanView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let act = |action| admin(ctx, AdminIntent::Members(action));
    let choices = ban.choices.iter().enumerate().map(|(index, option)| {
        let id = SharedString::from(format!("ban-choice-{index}"));
        let choose = act(AdminMemberIntent::SelectBan(option.choice));
        by_tab(
            chip(id, option.label.clone(), option.selected, Some(choose), t),
            t,
        )
    });
    let custom = ban.custom.as_ref();
    let custom = custom.map(|_| div().child(ctx.input(Field::BanDuration, cx)));
    let cancel = chip(
        "cancel-ban",
        CommonLabel::Cancel.text(ctx.lang),
        false,
        Some(act(AdminMemberIntent::CancelBan)),
        t,
    );
    let ban_now = danger_chip(
        "confirm-ban",
        MembersLabel::Ban.text(ctx.lang),
        act(AdminMemberIntent::ConfirmBan),
        t,
    );
    let ends = div()
        .debug_selector(|| "ban-ends".into())
        .flex()
        .justify_end()
        .gap(t.space.xs)
        .child(by_tab(cancel, t))
        .child(by_tab(ban_now, t));
    div()
        .debug_selector(|| "ban-choice".into())
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.lg)
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .child(div().flex().flex_wrap().gap(t.space.xs).children(choices))
        .children(custom.map(|field| field.debug_selector(|| "ban-duration".into())))
        .children(error_text(ban.error.as_ref(), t))
        .child(ends)
}
