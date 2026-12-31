//! Settings of a channel (F583), in the third column of the "Canaux" tab: in
//! groups, each choice applied at once, in the panel of the page
//! ([`super::admin_panel`]).

use disvoice_client_core::app::{
    AdminChannelIntent, AdminChannelsView, AdminIntent, ChannelSettingsView, Intent, SelectView,
    VoiceSettingsView,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Styled as _, div,
};

use super::select::select_in_row;
use super::widgets::caption;
use super::{Ctx, admin_panel, admin_storage};

/// The column of the settings of a channel, `top` under the top of the page.
pub(super) fn column(
    view: &AdminChannelsView,
    refused: Option<&String>,
    top: Pixels,
    dim: impl FnOnce(Div) -> Div,
    ctx: &Ctx,
) -> Option<Div> {
    let shown = view
        .settings
        .as_ref()
        .map(|settings| channel(settings, ctx));
    let empty = AdminLabel::NoChannelChosen.text(ctx.lang);
    admin_panel::column(shown, empty, refused, top, dim, ctx)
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
    admin_panel::settings(
        format!("settings-of-{}", view.id),
        (&view.name, &view.place),
        Intent::Admin(AdminIntent::Channels(AdminChannelIntent::CloseSettings)),
        settings,
        ctx,
    )
}

/// What only a voice channel has.
fn voice_groups(voice: &VoiceSettingsView, ctx: &Ctx) -> [Div; 2] {
    let media = [&voice.share, &voice.webcam, &voice.playback];
    [
        group(AdminLabel::VoiceGroup, &[&voice.bitrate], ctx),
        group(AdminLabel::MediaGroup, &media, ctx),
    ]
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
