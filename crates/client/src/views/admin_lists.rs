//! "Canaux" tab (F580, F582) of the administration page: the line that
//! creates a channel, « Tous les canaux », then the categories and their
//! channels, in the order of the left bar. Their settings are beside
//! ([`super::admin_settings`]). Also what the tab shares with "Membres"
//! ([`super::admin_members`]).

use disvoice_client_core::app::{
    AdminCategoryView, AdminChannelIntent, AdminChannelView, AdminChannelsView, AdminGroupView,
    AdminIntent, AdminTarget, AllChannelsView, ChannelKindView, ConfirmView, Field, GearView,
    Intent, NameView, SettingsScope,
};
use disvoice_client_core::i18n::{AdminLabel, CommonLabel};
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::Ctx;
use super::admin_moves::{Drops, Rank, handle};
use super::admin_see_as::eye;
use super::admin_settings::place_id;
use super::controls::{by_tab, chip, tool_button};
use super::role_pill::dot;
use super::select::select_in_row;
use super::widgets::{Ground, Look, channel_sign, clickable, confirm, inline_name};
use crate::icons;

/// Click that passes along an administration action.
pub(super) fn admin(
    ctx: &Ctx,
    action: AdminIntent,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    ctx.intents.on_click(Intent::Admin(action))
}

fn act(
    ctx: &Ctx,
    action: AdminChannelIntent,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    admin(ctx, AdminIntent::Channels(action))
}

/// List row, separated from the next by a rule.
pub(super) fn row(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    line(ctx)
        .py(t.space.xs)
        .border_b(t.size.border)
        .border_color(t.color.divider)
}

fn line(ctx: &Ctx) -> Div {
    div().flex().items_center().gap(ctx.theme.space.md)
}

/// What a field of the tab shows while it is empty.
pub(crate) fn placeholder(field: Field) -> Option<AdminLabel> {
    if field == Field::NewChannel {
        Some(AdminLabel::NewChannel)
    } else if field == Field::NewCategory {
        Some(AdminLabel::NewCategory)
    } else if field == Field::NewRole {
        Some(AdminLabel::NewRole)
    } else {
        None
    }
}

/// The creation of a channel, the list, then the creation of a category.
pub(crate) fn channels_tab(view: &AdminChannelsView, ctx: &Ctx, cx: &App) -> Div {
    let gap = ctx.theme.space.x2l;
    let drops = Drops::new(view, ctx, cx);
    let head = div()
        .flex()
        .flex_col()
        .gap(gap)
        .child(new_channel(view, ctx, cx))
        .children(view.all.as_ref().map(|all| all_channels(all, ctx)));
    let groups = view.groups.iter().enumerate();
    let groups = groups.map(|shown| group(shown, gap, &drops, ctx, cx));
    // Down to the bottom of the page: a row let go there goes to the end.
    let end = div().flex_grow().child(new_category(view, ctx, cx));
    div()
        .flex()
        .flex_col()
        .min_h_full()
        .gap(gap)
        .child(drops.over_the_list(head, gap))
        .children(groups)
        .child(drops.under_the_list(end, gap))
}

/// Name, kind and category of a channel to create, on one line (F582).
fn new_channel(view: &AdminChannelsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let kind = |id: &'static str, label: AdminLabel, kind: ChannelKindView| {
        chip(
            id,
            label.text(ctx.lang),
            view.new_kind == kind,
            Some(act(ctx, AdminChannelIntent::SetNewChannelKind(kind))),
            t,
        )
        .flex_none()
    };
    let kinds = div()
        .flex()
        .flex_none()
        .gap(t.space.xs)
        .child(kind(
            "kind-text",
            AdminLabel::TextKind,
            ChannelKindView::Text,
        ))
        .child(kind(
            "kind-voice",
            AdminLabel::VoiceKind,
            ChannelKindView::Voice,
        ));
    let field = div()
        .debug_selector(|| "new-channel".into())
        .flex_1()
        .min_w_0()
        .child(ctx.input(Field::NewChannel, cx));
    // A long name of category ends with an ellipsis.
    let parent = select_in_row(&view.new_parent, ctx)
        .flex_none()
        .w(t.size.admin_new_parent);
    line(ctx)
        .gap(t.space.sm)
        .debug_selector(|| "creation".into())
        .child(field)
        .child(kinds)
        .child(parent)
        .child(create(
            "create-channel",
            AdminChannelIntent::CreateChannel,
            ctx,
        ))
}

fn create(id: &'static str, action: AdminChannelIntent, ctx: &Ctx) -> Stateful<Div> {
    let label = CommonLabel::Create.text(ctx.lang);
    let button = chip(id, label, true, Some(act(ctx, action)), ctx.theme);
    button.debug_selector(|| id.into()).flex_none()
}

/// « Nouvelle catégorie », or its field once pressed (F582).
fn new_category(view: &AdminChannelsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    if view.new_category.is_none() {
        let button = div()
            .id("new-category")
            .debug_selector(|| "new-category".into())
            .flex()
            .items_center()
            .gap(t.space.sm)
            .px(t.space.md)
            .py(t.space.xs)
            .rounded(t.radius.md)
            .border(t.size.border)
            .border_color(t.color.transparent)
            .text_size(t.text.sm)
            .text_color(t.color.secondary)
            .child(small_icon(icons::PLUS, ctx))
            .child(AdminLabel::NewCategory.text(ctx.lang));
        let open = act(ctx, AdminChannelIntent::NewCategory);
        return div()
            .flex()
            .child(by_tab(clickable(button, Some(open), t), t));
    }
    let field = div()
        .flex_1()
        .min_w_0()
        .child(ctx.input(Field::NewCategory, cx));
    let cancel = chip(
        "cancel-category",
        CommonLabel::Cancel.text(ctx.lang),
        false,
        Some(act(ctx, AdminChannelIntent::CancelCategory)),
        t,
    );
    line(ctx)
        .child(field)
        .child(create(
            "create-category",
            AdminChannelIntent::CreateCategory,
            ctx,
        ))
        .child(cancel.flex_none())
}

/// A category, then its channels; `gap`: room between two groups.
fn group(
    (at, view): (usize, &AdminGroupView),
    gap: Pixels,
    drops: &Drops,
    ctx: &Ctx,
    cx: &App,
) -> Div {
    // What is over the first group has its own zone.
    let above = if at == 0 { Pixels::ZERO } else { gap };
    let category = view.category.as_ref();
    let inside = category.map(|category| category.id);
    let head = category.map(|category| {
        let target = AdminTarget::Category(category.id);
        let row = category_row(category, (None, at), ctx, cx);
        drops.on_row(row, target, above)
    });
    let channels = view.channels.iter().enumerate().map(|(rank, channel)| {
        let target = AdminTarget::Channel(channel.id);
        let row = channel_row(channel, (inside, rank), ctx, cx);
        drops.on_row(row, target, Pixels::ZERO)
    });
    let group = div()
        .debug_selector(|| "group".into())
        .flex()
        .flex_col()
        .children(head)
        .children(channels);
    let target = category.map(|category| AdminTarget::Category(category.id));
    drops.on_group(group, target, above)
}

/// « Tous les canaux »: a name and a gear, nothing to move nor to delete.
fn all_channels(view: &AllChannelsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    line(ctx)
        .debug_selector(|| "all-channels".into())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(t.text.md)
                .font_weight(t.weight.semibold)
                .child(SharedString::from(view.name.clone())),
        )
        .child(gear(SettingsScope::Server, &view.gear, ctx))
}

/// A category: the layers, its name, its gear, and a thin line above (D47).
fn category_row(view: &AdminCategoryView, rank: Rank, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let sign = small_icon(icons::LAYERS, ctx).into_any_element();
    let place = Row {
        target: AdminTarget::Category(view.id),
        rank,
        name: &view.name,
        delete: &view.delete,
    };
    let name = div().font_weight(t.weight.semibold);
    let scope = SettingsScope::Category {
        category_id: view.id,
    };
    let gear = view.gear.as_ref().map(|view| gear(scope, view, ctx));
    let own = gear.map(|gear| div().flex().child(gear));
    place_row(place, sign, name, own, ctx, cx)
        .pt(t.space.md)
        .border_t(t.size.border)
        .border_color(t.color.divider)
}

/// A channel: its sign, its name, its eye, its gear, then its trash.
fn channel_row(view: &AdminChannelView, rank: Rank, ctx: &Ctx, cx: &App) -> Div {
    let place = Row {
        target: AdminTarget::Channel(view.id),
        rank,
        name: &view.name,
        delete: &view.delete,
    };
    let sign = channel_sign(view.kind).into_any_element();
    let see_as = view.see_as.as_ref();
    let see_as = see_as.map(|see_as| eye(&format!("channel-{}", view.id), see_as, ctx));
    let scope = SettingsScope::Channel {
        channel_id: view.id,
    };
    let gear = view.gear.as_ref().map(|view| gear(scope, view, ctx));
    let own = div()
        .flex()
        .items_center()
        .gap(ctx.theme.space.xs)
        .children(see_as)
        .children(gear);
    place_row(place, sign, div(), Some(own), ctx, cx)
}

/// What a category and a channel share on their row.
struct Row<'a> {
    target: AdminTarget,
    rank: Rank,
    name: &'a NameView,
    delete: &'a ConfirmView,
}

/// Handle, sign, name and pencil, then the commands at the right end: its
/// `own` before the trash. A long name ends with an ellipsis (F272).
fn place_row(
    view: Row,
    sign: gpui::AnyElement,
    name: Div,
    own: Option<Div>,
    ctx: &Ctx,
    cx: &App,
) -> Div {
    let t = ctx.theme;
    let name = name
        .truncate()
        .text_size(t.text.md)
        .child(SharedString::from(view.name.text.clone()));
    let field = ctx.input(Field::Rename, cx);
    let sign = div()
        .flex()
        .flex_none()
        .justify_center()
        .w(t.size.channel_mark)
        .text_color(t.color.faint)
        .child(sign);
    let commands = div()
        .debug_selector(|| "commands".into())
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.xs)
        .children(own)
        .child(confirm(view.delete, Look::Trash, ctx.intents, t));
    let row = line(ctx)
        .debug_selector(|| "place".into())
        .py(t.space.xs)
        .child(handle(view.target, &view.name.text, view.rank, ctx))
        .child(sign)
        .child(inline_name(
            name,
            view.name,
            field,
            Ground::Page,
            ctx.intents,
            t,
        ))
        .child(div().flex_1())
        .child(commands);
    ctx.list_moves.in_sight(row, view.target, view.rank)
}

/// Opens the settings of this place, or closes them when they are (F583); a
/// dot says that it has values of its own (F612).
fn gear(scope: SettingsScope, view: &GearView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let ground = match view.open {
        true => t.color.selected,
        false => t.color.transparent,
    };
    let place = place_id(scope);
    let (id, selector) = (format!("gear-{place}"), format!("gear-{place}"));
    let button = tool_button(SharedString::from(id), icons::SETTINGS, &view.hint, t)
        .debug_selector(move || selector)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .bg(ground)
        .on_click(ctx.intents.on_click(view.press.clone()));
    let dot = view.own.then(|| {
        dot(t.color.accent, t)
            .debug_selector(move || format!("dot-{place}"))
            .absolute()
            .top_0()
            .right_0()
    });
    div()
        .relative()
        .flex()
        .flex_none()
        .child(by_tab(button, t))
        .children(dot)
}

fn small_icon(path: &'static str, ctx: &Ctx) -> Svg {
    let t = ctx.theme;
    svg()
        .path(path)
        .flex_none()
        .size(t.size.icon_sm)
        .text_color(t.color.secondary)
}
