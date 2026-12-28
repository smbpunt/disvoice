//! "Notifications" tab of the settings (F349): « Notifications système »
//! with what the system says of its authorization and, under a refusal,
//! « Ouvrir les réglages du système » (F348); « Niveau par défaut » as a
//! row of exclusive choices; « Me notifier pour @tous »; « Me prévenir
//! quand on répond à mes messages » (F216); « Masquer l'aperçu »; « Couper
//! les sons de messages quand le système est en « Ne pas déranger » »,
//! greyed where the system's mode cannot be read (F344). Also
//! the « Notifications » menu of a server or a place (F342). Texts and
//! choices come from the view.

use disvoice_client_core::app::{CheckboxView, LevelMenuView, LevelOption, NotificationsView};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::Ctx;
use super::controls::{chip, setting, toggle, toggle_disabled};
use super::settings::section;
use super::widgets::{ButtonKind, button, raised, section_label};
use crate::icons;

/// Content of the tab.
pub(crate) fn render(view: &NotificationsView, ctx: &Ctx) -> Div {
    section(&view.title, ctx)
        .child(system(view, ctx))
        .child(levels(
            &view.default_level_title,
            "default-level",
            &view.default_levels,
            ctx,
        ))
        .child(checkbox("notifications-everyone", &view.everyone, ctx))
        .child(checkbox("reply-notice", &view.replies, ctx))
        .child(checkbox(
            "notifications-hide-preview",
            &view.hide_preview,
            ctx,
        ))
        .child(setting(
            "notifications-quiet-sounds",
            &view.quiet_sounds,
            ctx,
        ))
}

/// A box of the tab.
fn checkbox(id: &'static str, view: &CheckboxView, ctx: &Ctx) -> Div {
    div().child(toggle(id, &view.label, view.on, view.intent.clone(), ctx))
}

/// The system box, what the system says under it and, under a refusal,
/// the button to its settings (F348).
fn system(view: &NotificationsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let state = view.system.note.as_ref().map(|line| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.secondary)
            .child(SharedString::from(line.clone()))
    });
    let open_settings = view.open_settings.as_ref().map(|(label, intent)| {
        div().child(button(
            "notifications-open-settings",
            label.clone(),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(intent.clone())),
            t,
        ))
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(system_box(view, ctx))
        .children(state)
        .children(open_settings)
}

/// « Notifications système », greyed where the system offers none
/// (F129).
fn system_box(view: &NotificationsView, ctx: &Ctx) -> Div {
    let system = &view.system;
    let id = "notifications-system";
    if system.enabled {
        div().child(toggle(
            id,
            &system.label,
            system.on,
            system.intent.clone(),
            ctx,
        ))
    } else {
        div().child(toggle_disabled(id, &system.label, system.on, ctx.theme))
    }
}

/// Row of the three levels, under a title.
fn levels(title: &str, id: &str, options: &[LevelOption], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(title, t))
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .children(options.iter().enumerate().map(|(index, option)| {
                    chip(
                        SharedString::from(format!("{id}-{index}")),
                        option.label.clone(),
                        option.selected,
                        Some(ctx.intents.on_click(option.intent.clone())),
                        t,
                    )
                })),
        )
}

/// « Notifications » menu of the server or of a place, over the channel
/// list (F342): its title, then the three levels, the one that applies
/// ticked; for a voice channel, the entry of its queue (F528).
pub(crate) fn level_menu(menu: &LevelMenuView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    raised(t)
        .absolute()
        .top(t.size.header)
        .left(t.space.md)
        .right(t.space.md)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .child(section_label(&menu.title, t).px(t.space.lg).py(t.space.sm))
        .children(menu.options.iter().enumerate().map(|(index, option)| {
            let mark = if option.selected { "\u{2713}" } else { "" };
            entry(format!("level-menu-{index}"), &option.label, ctx)
                .child(div().text_color(t.color.accent_text).child(mark))
                .on_click(ctx.intents.on_click(option.intent.clone()))
        }))
        .children(
            menu.queues
                .iter()
                .enumerate()
                .map(|(index, (label, intent))| {
                    entry(format!("level-menu-queue-{index}"), label, ctx)
                        .on_click(ctx.intents.on_click(intent.clone()))
                }),
        )
}

/// Entry of the menu, whose caller adds the click.
fn entry(id: String, label: &str, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .text_size(t.text.md)
        .cursor_pointer()
        .text_color(t.color.text)
        .hover(move |style| style.bg(hover))
        .child(div().flex_1().child(SharedString::from(label.to_owned())))
}

/// Crossed bell of a place set to « Rien » (F343).
pub(crate) fn muted_mark(ctx: &Ctx) -> Svg {
    let t = ctx.theme;
    svg()
        .path(icons::BELL_OFF)
        .size(t.size.icon)
        .flex_none()
        .text_color(t.color.faint)
}
