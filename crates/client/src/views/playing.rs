//! What a voice channel plays beside its participants (F527): its music, like
//! one more participant tagged as a bot, whose click opens its card, and its
//! video, a line of the channel list only. Neither is a participant.

use disvoice_client_core::app::{ChannelItem, MusicView, PlayingView};
use disvoice_client_core::i18n::PlaybackLabel;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::Ctx;
use super::widgets::{caption, one_line};
use crate::playback_icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Its pictogram.
pub(crate) fn pictogram(playing: &PlayingView, t: &Theme) -> Svg {
    svg()
        .path(playback_icons::kind(playing.kind))
        .size(t.size.icon_sm)
        .flex_none()
        .text_color(t.color.accent_text)
}

/// The music in the place of a photo, `size` wide, its pictogram `icon` wide.
pub(super) fn disc(playing: &PlayingView, (size, icon): (Pixels, Pixels), t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_full()
        .bg(t.color.accent_soft)
        .child(
            pictogram(playing, t)
                .size(icon)
                .text_color(t.color.accent_ink),
        )
}

/// "Bot", beside its name: nobody is there.
pub(super) fn tag(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex_none()
        .px(t.space.sm)
        .rounded(t.radius.xs)
        .bg(t.color.accent_soft)
        .text_color(t.color.accent_ink)
        .text_size(t.text.micro)
        .font_weight(t.weight.semibold)
        .child(PlaybackLabel::Bot.text(ctx.lang))
}

/// Lines of the channel list, under the participants (F527): the music, then
/// the video.
pub(crate) fn rows(channel: &ChannelItem, ctx: &Ctx) -> impl Iterator<Item = Stateful<Div>> {
    let music = channel.music.as_ref();
    let music = music.map(|music| {
        let id = format!("playing-{}-music", channel.id);
        music_row(id, music, ctx)
    });
    let video = channel.video.as_ref();
    let video = video.map(|video| {
        let id = format!("playing-{}-video", channel.id);
        video_row(id, video, ctx)
    });
    music.into_iter().chain(video)
}

/// Like the line of a participant.
fn music_row(id: String, music: &MusicView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let text = t.color.text;
    let playing = &music.playing;
    let photo = disc(playing, (t.size.avatar_sm, t.size.icon_sm), t);
    row(id, ctx)
        .text_size(t.text.md)
        .cursor_pointer()
        .hover(move |style| style.text_color(text))
        // As wide as the avatars above, with their ring.
        .child(photo.m(t.size.border_thick))
        .child(one_line(playing.label.clone()).flex_1())
        .child(tag(ctx))
        .tooltip(Tooltip::text(playing.title.clone()))
        .on_click(ctx.intents.on_open_music(music))
}

fn video_row(id: String, playing: &PlayingView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    row(id, ctx)
        .text_size(t.text.sm)
        .child(pictogram(playing, t))
        .child(one_line(playing.title.clone()).flex_1())
        .child(caption(playing.label.clone(), t).flex_none())
        .tooltip(Tooltip::text(playing.title.clone()))
}

fn row(id: String, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(t.space.md)
        .pl(t.size.indent)
        .py(t.space.hair)
        .text_color(t.color.body)
}

/// The music among the large participants, ringed while its card is open.
/// `sized`: the caller gives the size, as in the gallery of the webcams.
pub(crate) fn tile(music: &MusicView, sized: bool, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let playing = &music.playing;
    let ring = if music.open {
        t.color.text
    } else {
        t.color.transparent
    };
    let photo = div()
        .flex_none()
        .p(t.space.xs)
        .rounded_full()
        .border(t.size.ring)
        .border_color(ring)
        .child(disc(playing, (t.size.avatar_xl, t.size.tile), t));
    let place = div().flex().items_center().justify_center().child(photo);
    let texts = under(playing, ctx);
    let tile = div()
        .id("call-music")
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.xl)
        .cursor_pointer()
        .tooltip(Tooltip::text(playing.title.clone()))
        .on_click(ctx.intents.on_open_music(music));
    if sized {
        tile.child(place.flex_1().min_h_0().w_full()).child(texts)
    } else {
        // As wide as an avatar and its ring: a long title is cut.
        let width = t.size.avatar_xl + t.space.x5l;
        tile.w(width).child(place).child(texts)
    }
}

/// Its name and its title, under its picture.
fn under(playing: &PlayingView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let name = one_line(playing.label.clone())
        .text_size(t.text.lg)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text);
    let name = div()
        .flex()
        .items_center()
        .max_w_full()
        .gap(t.space.sm)
        .child(name)
        .child(tag(ctx));
    let title = one_line(playing.title.clone())
        .max_w_full()
        .text_size(t.text.sm)
        .text_color(t.color.muted);
    div()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .max_w_full()
        .gap(t.space.hair)
        .child(name)
        .child(title)
}

/// In the small row above the watched videos.
pub(crate) fn small(music: &MusicView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let playing = &music.playing;
    let photo = disc(playing, (t.size.avatar_lg, t.size.icon_lg), t);
    div()
        .id("call-music-small")
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .gap(t.space.xs)
        .max_w(t.size.avatar_xl)
        .cursor_pointer()
        // As high as the avatars beside it, with their ring.
        .child(photo.m(t.size.border_thick + t.space.hair))
        .child(
            div()
                .flex()
                .items_center()
                .max_w_full()
                .gap(t.space.xs)
                .child(
                    caption(playing.label.clone(), t)
                        .text_color(t.color.text)
                        .truncate(),
                )
                .child(tag(ctx)),
        )
        .tooltip(Tooltip::text(playing.title.clone()))
        .on_click(ctx.intents.on_open_music(music))
}
