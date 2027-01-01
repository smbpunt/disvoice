//! Settings of the server, of a category or of a channel (F583, F611, F612), in
//! the third column of the "Canaux" tab: two parts, « Qui peut ? » and the other
//! settings, each choice applied at once, in the panel of the page
//! ([`super::admin_panel`]). A value that comes from above is greyed and says
//! from where; one of its own has an arrow that gives it back.

use disvoice_client_core::app::{
    ActionView, AdminChannelIntent, AdminChannelsView, AdminIntent, AllowedView,
    FollowedSelectView, Intent, OriginView, OtherSettingsView, PaneTabView, PaneView,
    ScopeContentView, ScopeSettingsView, SettingsPane, SettingsScope, WhoView,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{
    Div, Hsla, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::check_list::{Beside, check_list};
use super::controls::{by_tab, chip, tool_button};
use super::select::select_from;
use super::widgets::{caption, clickable};
use super::{Ctx, Pen, admin_panel};
use crate::icons;
use crate::theme::Theme;

/// The column of the settings, `top` under the top of the page; none for
/// whoever they are not for.
pub(super) fn column(
    view: &AdminChannelsView,
    refused: Option<&String>,
    top: Pixels,
    dim: impl FnOnce(Div) -> Div,
    ctx: &Ctx,
) -> Option<Div> {
    let shown = view.settings.as_ref().map(|settings| panel(settings, ctx));
    let empty = view.settings_hint.as_deref()?;
    admin_panel::column(shown, empty, refused, top, dim, ctx)
}

/// A name of its own for each place.
pub(super) fn place_id(scope: SettingsScope) -> String {
    match scope {
        SettingsScope::Server => "server".to_owned(),
        SettingsScope::Category { category_id } => format!("category-{category_id}"),
        SettingsScope::Channel { channel_id } => format!("channel-{channel_id}"),
    }
}

/// Its name, then its settings, which scroll.
fn panel(view: &ScopeSettingsView, ctx: &Ctx) -> Div {
    let (pane, body) = match &view.content {
        Ok(read) => (shown_pane(read), content(read, ctx)),
        Err(why) => (
            "unread",
            div().child(caption(why.clone(), ctx.theme).whitespace_normal()),
        ),
    };
    admin_panel::settings(
        format!("settings-of-{}-{pane}", place_id(view.scope)),
        (&view.name, &view.place),
        Intent::Admin(AdminIntent::Channels(AdminChannelIntent::CloseSettings)),
        body,
        ctx,
    )
}

fn shown_pane(view: &ScopeContentView) -> &'static str {
    match view.pane {
        PaneView::Who(_) => pane_id(SettingsPane::Who),
        PaneView::Others(_) => pane_id(SettingsPane::Others),
    }
}

fn pane_id(pane: SettingsPane) -> &'static str {
    match pane {
        SettingsPane::Who => "pane-who",
        SettingsPane::Others => "pane-others",
    }
}

fn content(view: &ScopeContentView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let tabs = div()
        .flex()
        .flex_wrap()
        .gap(t.space.sm)
        .children(view.panes.iter().map(|pane| pane_tab(pane, ctx)));
    let pane = match &view.pane {
        PaneView::Who(who) => lists(who, ctx),
        PaneView::Others(others) => selects(others, ctx),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .children(view.reset.as_ref().map(|reset| give_all_back(reset, ctx)))
        .child(tabs)
        .child(pane)
}

/// « Tout reprendre de la catégorie ».
fn give_all_back(view: &ActionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let button = div()
        .id("give-all-back")
        .debug_selector(|| "give-all-back".into())
        .flex()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .text_size(t.text.sm)
        .child(
            svg()
                .path(icons::GIVE_BACK)
                .flex_none()
                .size(t.size.icon_sm)
                .text_color(t.color.secondary),
        )
        .child(SharedString::from(view.label.clone()));
    let press = ctx.intents.on_click(view.intent.clone());
    div()
        .flex()
        .child(by_tab(clickable(button, Some(press), t), t))
}

/// « Qui peut ? », with how many values of its own.
fn pane_tab(view: &PaneTabView, ctx: &Ctx) -> Stateful<Div> {
    let (t, id) = (ctx.theme, pane_id(view.pane));
    let label = match view.own {
        Some(own) => format!("{} ({own})", view.label),
        None => view.label.clone(),
    };
    let press = ctx.intents.on_click(view.show());
    let button = chip(id, label, view.shown, Some(press), t);
    by_tab(button.debug_selector(|| id.into()), t)
}

/// The lists of roles: those of every channel, then those of the voice ones.
fn lists(view: &WhoView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let group = |lists: &[AllowedView]| {
        let lists = lists.iter().map(|view| allowed(view, ctx));
        column_of(t).gap(t.space.x2l).children(lists)
    };
    let voice = (!view.voice.is_empty()).then(|| {
        column_of(t)
            .child(title(&view.voice_title, t))
            .child(group(&view.voice))
    });
    column_of(t)
        .gap(t.space.x3l)
        .child(group(&view.everywhere))
        .children(voice)
        .child(caption(view.note.clone(), t).whitespace_normal())
}

fn allowed(view: &AllowedView, ctx: &Ctx) -> Div {
    let beside = Beside {
        value: tint(&view.origin, ctx.theme),
        origin: origin(view.list.id.as_str(), &view.origin, ctx),
    };
    div()
        .debug_selector(|| "setting".into())
        .flex()
        .flex_col()
        .gap(ctx.theme.space.xs)
        .child(check_list(&view.list, beside, Pen::from(ctx)))
        .children(except(view.except.as_ref(), ctx.theme))
}

/// The other settings, in groups.
fn selects(view: &OtherSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hint = caption(view.keep_hint.clone(), t).whitespace_normal();
    let keep = group(
        AdminLabel::KeepGroup,
        &[&view.keep_files, &view.keep_messages],
        ctx,
    );
    let bitrate = view.bitrate.as_ref();
    column_of(t)
        .gap(t.space.x3l)
        .child(group(
            AdminLabel::MessagesGroup,
            &[&view.history, &view.formatting],
            ctx,
        ))
        .child(keep.child(hint))
        .children(bitrate.map(|bitrate| group(AdminLabel::VoiceGroup, &[bitrate], ctx)))
}

/// A title, then its settings.
fn group(name: AdminLabel, settings: &[&FollowedSelectView], ctx: &Ctx) -> Div {
    column_of(ctx.theme)
        .child(title(name.text(ctx.lang), ctx.theme))
        .children(settings.iter().map(|view| setting(view, ctx)))
}

/// What is set on the left, where its value comes from under it, its dropdown
/// on the right, all of one width.
fn setting(view: &FollowedSelectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let name = div()
        .whitespace_normal()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .child(SharedString::from(view.select.title.clone()));
    let (under, arrow) = match &view.origin {
        above @ OriginView::Above(_) => (origin("", above, ctx), None),
        own @ OriginView::Own(_) => (None, origin(view.select.id.as_str(), own, ctx)),
    };
    let texts = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(name)
        .children(under)
        .children(except(view.except.as_ref(), t));
    div()
        .debug_selector(|| "setting".into())
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(texts)
        .children(arrow)
        .child(
            select_from(&view.select, tint(&view.origin, t), ctx)
                .flex_none()
                .w(t.size.channel_setting),
        )
}

/// A value that comes from above is greyed.
fn tint(origin: &OriginView, t: &Theme) -> Hsla {
    match origin {
        OriginView::Above(_) => t.color.muted,
        OriginView::Own(_) => t.color.text,
    }
}

/// Where a value comes from, or the arrow that gives back one of its own.
/// `id`: a name of its own in the panel.
fn origin(id: &str, view: &OriginView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    match view {
        OriginView::Above(name) => Some(caption(name.clone(), t).min_w_0().truncate()),
        OriginView::Own(back) => back.as_ref().map(|back| {
            let id = SharedString::from(format!("give-back-{id}"));
            let button = tool_button(id, icons::GIVE_BACK, &back.label, t)
                .debug_selector(|| "give-back".into())
                .border(t.size.border)
                .border_color(t.color.transparent)
                .on_click(ctx.intents.on_click(back.intent.clone()));
            div().flex().flex_none().child(by_tab(button, t))
        }),
    }
}

/// « Sauf Salon vocal ».
fn except(text: Option<&String>, t: &Theme) -> Option<Div> {
    text.map(|text| {
        caption(text.clone(), t)
            .debug_selector(|| "except".into())
            .whitespace_normal()
    })
}

fn title(text: &str, t: &Theme) -> Div {
    div()
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(text.to_owned()))
}

fn column_of(t: &Theme) -> Div {
    div().flex().flex_col().gap(t.space.md)
}
