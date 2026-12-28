//! What a voice channel plays beside its participants (F527): the lines of the
//! channel list, and the places in the call view. The music and the video each
//! have theirs; neither is a participant.

use disvoice_client_core::app::{ChannelItem, PlayingKind, PlayingView};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::Ctx;
use super::widgets::{caption, card_surface, one_line};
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

/// Tells apart what is drawn of the music and of the video.
pub(super) fn kind_id(kind: PlayingKind) -> &'static str {
    match kind {
        PlayingKind::Music => "music",
        PlayingKind::Video => "video",
    }
}

/// Lines of the channel list, under the participants (F527): one for the
/// music, one for the video.
pub(crate) fn rows(channel: &ChannelItem, ctx: &Ctx) -> impl Iterator<Item = Stateful<Div>> {
    let playing = channel.playing.iter();
    playing.map(|playing| {
        let id = format!("playing-{}-{}", channel.id, kind_id(playing.kind));
        row(id, playing, ctx)
    })
}

fn row(id: String, playing: &PlayingView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(t.space.md)
        .pl(t.size.indent)
        .py(t.space.hair)
        .text_size(t.text.sm)
        .text_color(t.color.body)
        .child(pictogram(playing, t))
        .child(one_line(playing.title.clone()).flex_1())
        .child(caption(playing.label.clone(), t).flex_none())
        .tooltip(Tooltip::text(playing.title.clone()))
}

/// Among the large participants: neither a photo nor a name, since it is not
/// one of them, and nothing to click. `sized`: the caller gives the size, as
/// in the gallery of the webcams.
pub(crate) fn tile(playing: &PlayingView, sized: bool, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let place = card_surface(t)
        .flex()
        .items_center()
        .justify_center()
        .child(pictogram(playing, t).size(t.size.tile));
    let place = if sized {
        place.flex_1().min_h_0().w_full()
    } else {
        place.size(t.size.avatar_xl)
    };
    let texts = div()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .max_w_full()
        .gap(t.space.hair)
        .child(
            one_line(playing.title.clone())
                .max_w_full()
                .text_size(t.text.lg)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text),
        )
        .child(caption(playing.label.clone(), t).text_size(t.text.sm));
    let tile = div()
        .id(SharedString::from(format!(
            "call-playing-{}",
            kind_id(playing.kind)
        )))
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.xl)
        .child(place)
        .child(texts)
        .tooltip(Tooltip::text(playing.title.clone()));
    if sized {
        tile
    } else {
        // As wide as an avatar and its ring: a long title is cut.
        tile.w(t.size.avatar_xl + t.space.x5l)
    }
}

/// In the small row above the watched videos.
pub(crate) fn small(playing: &PlayingView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let place = card_surface(t)
        .flex()
        .items_center()
        .justify_center()
        .m(t.space.xs)
        .size(t.size.avatar_lg)
        .child(pictogram(playing, t).size(t.size.icon_lg));
    div()
        .id(SharedString::from(format!(
            "call-playing-small-{}",
            kind_id(playing.kind)
        )))
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .gap(t.space.xs)
        .max_w(t.size.avatar_xl)
        .child(place)
        .child(
            caption(playing.title.clone(), t)
                .max_w_full()
                .text_color(t.color.text)
                .truncate(),
        )
        .tooltip(Tooltip::text(format!(
            "{} \u{b7} {}",
            playing.label, playing.title
        )))
}
