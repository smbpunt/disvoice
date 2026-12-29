//! Call view (F181): the name of the voice channel one is in, its
//! participant count, the button of its chat (F184), then the large avatars,
//! ringed when they speak, with the pictogram of a muted microphone or
//! headset and a single state under the name. A click on an avatar
//! opens the profile (F24). A webcam takes the place of the avatar of its
//! owner ([`super::webcam`], F478); the watched videos, that of them all
//! ([`super::mosaic`], F185). What the channel plays is beside them (F527), the
//! banner of the music above, and the bar of the video at the bottom
//! ([`super::video_bar`], F528), under the player of who watches, which takes
//! the place of the avatars ([`super::player`], F530). Everything is computed
//! by `client-core`.

use disvoice_client_core::app::{
    CallView, Intent, NoticeView, ParticipantView, SeatFace, StatusTone, TileView, WebcamsView,
};
use disvoice_client_core::i18n::{CommonLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::square_button;
use super::widgets::{
    AvatarSize, Face, avatar, one_line, raised, speaking_halo, speaking_ring, title_text,
};
use super::{Ctx, mosaic, notice, participants, playback, player, playing, video_bar, webcam};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::{TipSide, Tooltip};

/// Call view, in place of the chat: the large avatars, or the watched
/// videos with the small webcams above (F185, F481). `said`: the information banner,
/// when it goes here (F559).
pub(crate) fn render(call: &CallView, said: Option<&NoticeView>, ctx: &Ctx) -> Div {
    let watch = call.watch.as_ref();
    let place = watch.and_then(|watch| watch.place.as_deref());
    let body = match (place, &call.mosaic) {
        (Some(said), _) => player::stage(call, said, ctx),
        (None, Some(videos)) => mosaic::render(call, videos, ctx),
        (None, None) if call.webcams.any_picture() => webcam::gallery(call, ctx),
        (None, None) => avatars(call, ctx),
    };
    let music = call.music_banner();
    let bar = call.video_bar();
    // Over the player, nothing takes room: it is then in the header.
    let lost = call.music_lost.as_ref();
    let lost = lost.filter(|_| !call.seats_the_player());
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(header(call, said, ctx))
        .children(music.map(|view| playback::strip(view, ctx)))
        .children(lost.map(|view| playback::music_lost(view, ctx)))
        .child(body.flex_1().min_h_0())
        .children(bar.map(|bar| video_bar::in_call(bar, ctx)))
}

/// The participants, large.
fn avatars(call: &CallView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let people = call.participants.iter();
    let people = people.map(|one| person(one, &call.webcams, ctx));
    let playing = call.playing.iter();
    let people = people.chain(playing.map(|playing| playing::tile(playing, false, ctx)));
    let people = div()
        .gap(t.space.x5l)
        .p(t.space.x4l)
        .children(people.collect::<Vec<_>>());
    div().child(centred("call-avatars", people))
}

/// People in lines in the middle of the room, scrolled from the first when they
/// do not all fit (F181). What scrolls does not centre: GPUI cannot scroll back
/// to what a centred content leaves above the top. The content grows to the
/// height of the room instead of having it as a least height, a percentage that
/// the layout ignores here.
pub(crate) fn centred(id: &'static str, people: Div) -> Stateful<Div> {
    let people = people
        .flex()
        .flex_wrap()
        .content_center()
        .justify_center()
        .w_full()
        .flex_grow()
        .flex_shrink_0();
    div()
        .id(id)
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .child(people)
}

/// Channel name, participant count, the button that opens the chat of the
/// channel without leaving the call (F184) and "Plus d'options", without action
/// for now (R3). The information banner takes their place, in the same height:
/// what is under it does not move, nor the player lose its room (F559); so does
/// the notice of the lost music (F549) while the player is under it.
fn header(call: &CallView, said: Option<&NoticeView>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.x2l)
        .flex_none()
        .h(t.size.call_header)
        .px(t.space.md);
    let lost = call.music_lost.as_ref();
    let lost = lost.filter(|_| call.seats_the_player());
    match (said, lost) {
        // The player is just under: it would hide a tooltip.
        (Some(said), _) => row.child(notice::bar(said, TipSide::Above, ctx).flex_1().min_w_0()),
        (None, Some(lost)) => row.child(playback::music_lost_line(lost, ctx).flex_1().min_w_0()),
        (None, None) => row.child(title(call, t)).child(header_buttons(call, ctx)),
    }
}

/// Channel name, truncated if needed, and participant count.
fn title(call: &CallView, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .min_w_0()
        .child(
            title_text(t.text.call_title, t)
                .truncate()
                .text_color(t.color.text)
                .child(SharedString::from(call.title.clone())),
        )
        .child(
            raised(t)
                .flex_none()
                .px(t.space.lg)
                .py(t.space.hair)
                .rounded_full()
                .text_size(t.text.sm)
                .font_weight(t.weight.medium)
                .child(SharedString::from(call.count.clone())),
        )
}

/// Square buttons of the header: the webcams (F478), the channel chat, then
/// "Plus d'options".
fn header_buttons(call: &CallView, ctx: &Ctx) -> Div {
    // The player is then just under.
    let side = if call.seats_the_player() {
        TipSide::Above
    } else {
        TipSide::Below
    };
    div()
        .flex()
        .flex_none()
        .gap(ctx.theme.space.md)
        .children(webcam::header_button(call, side, ctx))
        .child(square_button(
            "call-open-chat",
            icons::MESSAGE_SQUARE,
            (VoiceLabel::OpenChat.text(ctx.lang), side),
            Some(Intent::SelectChannel(call.channel)),
            ctx,
        ))
        .child(square_button(
            "call-more-options",
            icons::ELLIPSIS,
            (CommonLabel::MoreOptionsSoon.text(ctx.lang), side),
            None,
            ctx,
        ))
}

/// A participant: webcam or large avatar, name, state, and what to do about a
/// webcam that is not seen (F478); a click opens their profile.
pub(crate) fn person(
    participant: &ParticipantView,
    webcams: &WebcamsView,
    ctx: &Ctx,
) -> Stateful<Div> {
    let t = ctx.theme;
    let user = SharedString::from(participant.user.to_string());
    let seat = webcams.seat(participant.user);
    let (picture, note) = match seat {
        Some(SeatFace::Picture(tile)) => (filmed(participant, tile, ctx), None),
        Some(SeatFace::Photo(note)) => (photo(participant, ctx), Some(note)),
        None => (photo(participant, ctx), None),
    };
    let note = note.map(|note| webcam::note(user.clone(), note, ctx));
    let filmed = matches!(seat, Some(SeatFace::Picture(_)));
    // The gallery sizes the places: the picture takes what the texts leave.
    let picture = if webcams.any_picture() {
        picture.flex_1().min_h_0().w_full()
    } else {
        picture
    };
    div()
        .id(SharedString::from(format!("call-avatar-{user}")))
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.xl)
        .cursor_pointer()
        .child(picture)
        .child(texts(participant, filmed, ctx).children(note))
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(participant.card))
}

/// Name and state. Over a webcam nothing would be seen of the pictograms of
/// the microphone and the headset (F140): `filmed` puts them beside the name.
fn texts(participant: &ParticipantView, filmed: bool, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let status_color = match participant.status.tone() {
        StatusTone::Accent => t.color.accent_text,
        StatusTone::Alert => t.color.alert_text,
        StatusTone::Muted => t.color.muted,
    };
    let icons = participant.icons.iter().filter(|_| filmed);
    let name = one_line(participant.name.clone())
        .text_size(t.text.lg)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text);
    div()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .max_w_full()
        .gap(t.space.hair)
        .child(
            div()
                .flex()
                .items_center()
                .max_w_full()
                .gap(t.space.sm)
                .child(name)
                .children(icons.map(|state| participants::icon(state, t))),
        )
        .child(
            div()
                .text_size(t.text.sm)
                .text_color(status_color)
                .child(VoiceLabel::Status(participant.status).text(ctx.lang)),
        )
}

/// Their webcam, at the place of the photo.
fn filmed(participant: &ParticipantView, tile: &TileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    webcam::rectangle((participant, tile), (t.size.ring, size), ctx)
        .shadow(speaking_halo(participant.speaking, t))
        .children(webcam::wait(tile, ctx))
}

fn photo(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let centred = div().flex().items_center().justify_center();
    centred.child(ringed(participant, ctx))
}

/// Large avatar ringed, with its halo, when speaking (F25), with at the bottom
/// right the pictogram of their muted microphone or headset (F140).
fn ringed(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let badge = (!participant.icons.is_empty()).then(|| {
        raised(t)
            .absolute()
            .right(t.space.xs)
            .bottom(t.space.xs)
            .flex()
            .items_center()
            .justify_center()
            .gap(t.space.hair)
            .min_w(t.size.avatar_badge)
            .h(t.size.avatar_badge)
            .px(t.space.sm)
            .rounded_full()
            .children(
                participant
                    .icons
                    .iter()
                    .map(|state| participants::icon(state, t)),
            )
    });
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.ring, picture, t)
        .shadow(speaking_halo(participant.speaking, t))
        .relative()
        .p(t.space.xs)
        .children(badge)
}
