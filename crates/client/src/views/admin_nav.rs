//! Left column of the administration page (F575): the way back to the server,
//! the tabs, and in voice my channel with the microphone and the headset
//! (F577).

use disvoice_client_core::app::{AdminIntent, AdminTab, AdminView, ControlsView, Intent};
use disvoice_client_core::i18n::{
    AdminLabel, AdminText, GifLabel, Lang, LinkPreviewLabel, RolesLabel, ServerThemeLabel,
    StorageLabel,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{by_tab, mute_buttons};
use super::widgets::{ButtonKind, button, caption, panel};
use crate::intents::Intents;
use crate::theme::Theme;

/// The tabs, in the order of the column.
const TABS: [AdminTab; 8] = [
    AdminTab::Channels,
    AdminTab::Roles,
    AdminTab::Members,
    AdminTab::Server,
    AdminTab::Gifs,
    AdminTab::Storage,
    AdminTab::LinkPreviews,
    AdminTab::Theme,
];

/// The column; `controls`: those of the microphone and of the headset.
pub(super) fn column(admin: &AdminView, controls: &ControlsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let voice = admin.voice.as_ref();
    panel(t)
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.xs)
        .w(t.size.settings_column)
        .h_full()
        .p(t.space.x2l)
        .child(back(ctx.intents, ctx.lang, t))
        .child(
            caption(AdminText::Title(admin.title.clone()).text(ctx.lang), t)
                .font_weight(t.weight.semibold)
                .truncate()
                .px(t.space.md)
                .my(t.space.xs),
        )
        .child(tabs(admin.tab, ctx.intents, ctx.lang, t))
        .child(div().flex_1())
        .children(voice.map(|channel| voice_block(channel, controls, ctx)))
}

/// "Back to server": closes the page, whatever is open on it.
pub(crate) fn back(intents: &Intents, lang: Lang, t: &Theme) -> Stateful<Div> {
    let close = Intent::Admin(AdminIntent::Close);
    let label = AdminLabel::BackToServer.text(lang);
    let button = button(
        "admin-back",
        label,
        ButtonKind::Secondary,
        Some(intents.on_click(close)),
        t,
    );
    by_tab(button, t).flex_none()
}

/// The tabs, one under another.
pub(crate) fn tabs(current: AdminTab, intents: &Intents, lang: Lang, t: &Theme) -> Div {
    let rows = TABS.map(|shown| row(shown, shown == current, intents, lang, t));
    div().flex().flex_col().gap(t.space.xs).children(rows)
}

fn row(shown: AdminTab, open: bool, intents: &Intents, lang: Lang, t: &Theme) -> Stateful<Div> {
    let hover = t.color.hover;
    let (weight, color) = if open {
        (t.weight.semibold, t.color.text)
    } else {
        (t.weight.medium, t.color.secondary)
    };
    let row = div()
        .id(id(shown))
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        // Shown once Tab is on it.
        .border(t.size.border)
        .border_color(t.color.transparent)
        .cursor_pointer()
        .text_size(t.text.md)
        .font_weight(weight)
        .text_color(color)
        .when(open, |row| row.bg(t.color.selected))
        .hover(move |style| style.bg(hover))
        .child(label(shown, lang))
        .on_click(intents.on_click(Intent::Admin(AdminIntent::ShowTab(shown))));
    by_tab(row, t)
}

fn id(tab: AdminTab) -> &'static str {
    match tab {
        AdminTab::Channels => "tab-channels",
        AdminTab::Roles => "tab-roles",
        AdminTab::Members => "tab-members",
        AdminTab::Server => "tab-server",
        AdminTab::Gifs => "tab-gifs",
        AdminTab::Storage => "tab-storage",
        AdminTab::LinkPreviews => "tab-link-previews",
        AdminTab::Theme => "tab-theme",
    }
}

fn label(tab: AdminTab, lang: Lang) -> &'static str {
    match tab {
        AdminTab::Channels => AdminLabel::ChannelsTab.text(lang),
        AdminTab::Roles => RolesLabel::Tab.text(lang),
        AdminTab::Members => AdminLabel::MembersTab.text(lang),
        AdminTab::Server => AdminLabel::ServerTab.text(lang),
        AdminTab::Gifs => GifLabel::Tab.text(lang),
        AdminTab::Storage => StorageLabel::Tab.text(lang),
        AdminTab::LinkPreviews => LinkPreviewLabel::Tab.text(lang),
        AdminTab::Theme => ServerThemeLabel::Tab.text(lang),
    }
}

/// My voice channel, then the microphone and the headset.
fn voice_block(channel: &str, controls: &ControlsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.md)
        .pt(t.space.lg)
        .border_t(t.size.border)
        .border_color(t.color.divider)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(t.text.md)
                .font_weight(t.weight.semibold)
                .child(SharedString::from(channel.to_owned())),
        )
        .child(mute_buttons("admin", controls, ctx).flex_none())
}
