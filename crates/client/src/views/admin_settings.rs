//! Settings of a channel (F583), in the third column of the "Canaux" tab: in
//! groups, each choice applied at once. Beside the list when the window is
//! wide enough, over it otherwise (F576). Never in a layer painted after the
//! rest: its dropdowns are, and GPUI refuses one inside another.

use disvoice_client_core::app::{
    AdminChannelIntent, AdminChannelsView, AdminIntent, ChannelSettingsView, SelectView,
    VoiceSettingsView,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::admin_lists::admin;
use super::admin_storage;
use super::controls::{by_tab, tool_button};
use super::select::select_in_row;
use super::widgets::{caption, error_text, panel, title_text};
use crate::icons;
use crate::theme::Theme;

/// Where the settings go in the page, and their width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Place {
    /// A column of their own.
    Beside(Pixels),
    /// Over the list.
    Over(Pixels),
}

/// The place in a window `window` wide (F576).
pub(super) fn place(window: Pixels, t: &Theme) -> Place {
    let (least, most) = t.size.channel_settings;
    if window < t.size.channel_settings_beside {
        Place::Over(least)
    } else {
        let share = window * t.size.channel_settings_share;
        Place::Beside(share.clamp(least, most))
    }
}

/// The column, `top` under the top of the page; nothing over the list while no
/// channel is chosen. What the server refused is at the top of the list: over
/// it, the settings say it too.
pub(super) fn column(
    view: &AdminChannelsView,
    refused: Option<&String>,
    top: Pixels,
    dim: impl FnOnce(Div) -> Div,
    ctx: &Ctx,
) -> Option<Div> {
    let t = ctx.theme;
    let shown = view.settings.as_ref();
    let content = |shown: Option<&ChannelSettingsView>| match shown {
        Some(settings) => channel(settings, ctx),
        None => nothing_chosen(ctx),
    };
    match place(ctx.open_list.window.get().width, t) {
        Place::Beside(width) => Some(framed(dim(content(shown)), t).flex_none().w(width).h_full()),
        Place::Over(width) => shown.map(|_| {
            let refused = error_text(refused, t).map(|text| text.flex_none().whitespace_normal());
            let shown = div()
                .flex()
                .flex_col()
                .gap(t.space.xl)
                .children(refused)
                .child(dim(content(shown)).flex_1().min_h_0());
            // Opaque: a panel lets what is under it show through.
            div()
                .absolute()
                .top(top)
                .right(t.space.md)
                .bottom(t.space.md)
                .w(width)
                .occlude()
                .rounded(t.radius.panel)
                .bg(t.color.background)
                .child(framed(shown, t).size_full())
        }),
    }
}

fn framed(content: Div, t: &Theme) -> Div {
    panel(t)
        .debug_selector(|| "settings".into())
        .flex()
        .flex_col()
        .px(t.space.x4l)
        .py(t.space.x4l)
        .child(content.flex_1().min_h_0())
}

fn nothing_chosen(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let gear = svg()
        .path(icons::SETTINGS)
        .size(t.size.icon_lg)
        .text_color(t.color.faint);
    let text = caption(AdminLabel::NoChannelChosen.text(ctx.lang), t);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space.lg)
        .child(gear)
        .child(text.whitespace_normal().text_center())
}

/// Its name, then its settings, which scroll.
fn channel(view: &ChannelSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let removal = view.removal.as_ref();
    let hint = caption(view.keep_hint.clone(), t).whitespace_normal();
    let keep = group(
        AdminLabel::KeepGroup,
        &[&view.keep_files, &view.keep_messages],
        ctx,
    )
    .children(removal.map(|shown| admin_storage::removal(shown, ctx)))
    .child(hint);
    let settings = div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(t.space.x3l)
        .child(setting(&view.category, ctx))
        .child(group(
            AdminLabel::AccessGroup,
            &[&view.audience, &view.files],
            ctx,
        ))
        .child(group(
            AdminLabel::MessagesGroup,
            &[&view.history, &view.formatting],
            ctx,
        ))
        .child(keep)
        .children(view.voice.iter().flat_map(|voice| voice_groups(voice, ctx)));
    let scrolled = div()
        .id(SharedString::from(format!("settings-of-{}", view.id)))
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(settings);
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(header(view, ctx))
        .child(scrolled)
}

/// What only a voice channel has.
fn voice_groups(voice: &VoiceSettingsView, ctx: &Ctx) -> [Div; 2] {
    let media = [&voice.share, &voice.webcam, &voice.playback];
    [
        group(AdminLabel::VoiceGroup, &[&voice.bitrate], ctx),
        group(AdminLabel::MediaGroup, &media, ctx),
    ]
}

/// Name of the channel, what it is and where, and the cross.
fn header(view: &ChannelSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let name = title_text(t.text.xl, t)
        .truncate()
        .child(SharedString::from(view.name.clone()));
    let texts = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.hair)
        .child(name)
        .child(caption(view.place.clone(), t).truncate());
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(t.space.md)
        .child(texts)
        .child(cross(ctx))
}

fn cross(ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let label = AdminLabel::CloseSettings.text(ctx.lang);
    let button = tool_button("close-settings", icons::REMOVE, label, t)
        .debug_selector(|| "close-settings".into())
        .border(t.size.border)
        .border_color(t.color.transparent);
    let close = AdminIntent::Channels(AdminChannelIntent::CloseSettings);
    by_tab(button.on_click(admin(ctx, close)), t)
}

/// A title, then its settings.
fn group(title: AdminLabel, settings: &[&SelectView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let title = div()
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(title.text(ctx.lang));
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(title)
        .children(settings.iter().map(|view| setting(view, ctx)))
}

/// What is set on the left, its dropdown on the right, all of one width.
fn setting(view: &SelectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let title = div()
        .flex_1()
        .min_w_0()
        .whitespace_normal()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .child(SharedString::from(view.title.clone()));
    div()
        .debug_selector(|| "setting".into())
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(title)
        .child(
            select_in_row(view, ctx)
                .flex_none()
                .w(t.size.channel_setting),
        )
}
