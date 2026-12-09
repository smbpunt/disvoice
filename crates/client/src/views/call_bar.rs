//! Barre d'appel flottante, en bas de tous les écrans tant qu'on est en
//! vocal, réglages exclus (F166, F182) : état de la liaison (F07) et, hors
//! de la vue d'appel, le salon et le serveur, qui y ramènent, et le partage
//! qu'on regarde (F185) ; volume des voix ; micro et casque (F21, F139) ;
//! partage d'écran (« Partager » F117, F129 ; indicateur et « Arrêter »
//! F122, F124, F125) ; « Quitter ».
//! Tout est calculé par `client-core`.

use disvoice_client_core::app::{
    AppView, CallBarView, Intent, SendingView, ShareIntent, ShareView, VoiceBarView, VoiceLinkView,
};
use disvoice_client_core::i18n::{ShareLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip, mute_buttons};
use super::slider::slider;
use super::widgets::{ButtonKind, button, caption, error_text, raised};
use crate::tooltip::Tooltip;

/// Barre d'appel, centrée en bas de l'écran ; rien hors vocal. Jamais plus
/// large que la colonne : l'état de la liaison se coupe et le curseur
/// rétrécit jusqu'à sa largeur minimale ; au-delà, les boutons, qui
/// gardent leur taille, passent sur une seconde ligne. La taille minimale
/// de la fenêtre (thème) garantit que cette ligne tient.
pub(crate) fn render(view: &AppView, ctx: &Ctx) -> Option<Div> {
    let call = view.call.as_ref()?;
    let voice = view.voice.as_ref()?;
    let t = ctx.theme;
    let bar = raised(t)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.x2l)
        .min_w_0()
        .max_w_full()
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.card)
        .child(status(voice, call, ctx))
        .child(actions(view, ctx));
    Some(
        div()
            .flex()
            .flex_none()
            .w_full()
            .justify_center()
            .child(bar),
    )
}

/// État de la liaison et volume des voix : la partie qui cède. Le
/// curseur part de sa largeur minimale et prend la place laissée par
/// l'état, jusqu'à sa largeur normale ; l'état se coupe quand le curseur
/// est à son minimum.
fn status(voice: &VoiceBarView, call: &CallBarView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let volume = div()
        .flex_grow()
        .flex_basis(t.size.call_volume_min)
        .min_w(t.size.call_volume_min)
        .max_w(t.size.call_volume)
        .child(slider(&call.volume, "voice-volume", ctx.intents, t));
    div()
        .flex()
        .items_center()
        .gap(t.space.x2l)
        .flex_1()
        .min_w(t.size.call_link_min + t.space.x2l + t.size.call_volume_min)
        .child(link(voice, call, ctx).min_w(t.size.call_link_min))
        .child(volume)
}

/// Micro et casque, partage d'écran et « Quitter » : les boutons gardent
/// leur taille. Seul le libellé du partage émis se coupe, pour que la
/// rangée ne dépasse jamais la barre.
fn actions(view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .min_w_0()
        .max_w_full()
        .items_center()
        .gap(t.space.x2l)
        .child(mute_buttons("call", &view.controls, ctx).flex_none())
        .children(share(&view.share, ctx))
        .child(
            button(
                "call-leave",
                VoiceLabel::Leave.text(ctx.lang),
                ButtonKind::Primary,
                Some(ctx.intents.on_click(Intent::LeaveVoice)),
                t,
            )
            .flex_none(),
        )
}

/// État de la liaison et, hors de la vue d'appel, « salon / serveur »,
/// qui ramène à la vue d'appel (F166), et le partage regardé (F185).
fn link(voice: &VoiceBarView, call: &CallBarView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let color = match voice.link {
        VoiceLinkView::Connected => t.color.online_text,
        VoiceLinkView::Connecting | VoiceLinkView::Reconnecting => t.color.pending_ink,
        VoiceLinkView::Unreachable => t.color.danger_text,
    };
    let hover = t.color.accent_text;
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(t.text.sm)
                .font_weight(t.weight.medium)
                .text_color(color)
                .truncate()
                .child(SharedString::from(voice.status.clone())),
        )
        .children(call.place.as_ref().map(|place| {
            caption(place.clone(), t)
                .id("call-place")
                .truncate()
                .cursor_pointer()
                .hover(move |style| style.text_color(hover))
                .tooltip(Tooltip::text(VoiceLabel::BackToCall.text(ctx.lang)))
                .on_click(ctx.intents.on_click(Intent::OpenCall))
        }))
        .children(
            call.watching
                .clone()
                .map(|text| caption(text, t).truncate()),
        )
}

/// « Partager », ou l'indicateur du partage émis tant qu'il dure.
fn share(share: &ShareView, ctx: &Ctx) -> Option<Div> {
    if let Some(sending) = &share.sending {
        return Some(sending_bar(sending, ctx));
    }
    let button = share.button.as_ref()?;
    let on_click = button
        .enabled
        .then(|| ctx.intents.on_click(Intent::Share(ShareIntent::Open)));
    Some(
        div().flex().flex_none().child(
            chip(
                "share-open",
                ShareLabel::ShareScreen.text(ctx.lang),
                false,
                on_click,
                ctx.theme,
            )
            .tooltip(Tooltip::text(button.hint.clone())),
        ),
    )
}

/// Indicateur permanent : ce qui est partagé, « sans son » (F122), le
/// problème en cours (F125), et « Arrêter ».
fn sending_bar(sending: &SendingView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let color = if sending.live {
        t.color.online_text
    } else {
        t.color.pending_ink
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.medium)
                        .text_color(color)
                        .truncate()
                        .child(SharedString::from(sending.label.clone())),
                )
                .children(
                    sending
                        .silent
                        .clone()
                        .map(|text| caption(text, t).truncate()),
                )
                .children(error_text(sending.error.as_ref(), t).map(|text| text.truncate())),
        )
        .child(
            danger_chip(
                "share-stop",
                ShareLabel::Stop.text(ctx.lang),
                ctx.intents.on_click(Intent::Share(ShareIntent::Stop)),
                t,
            )
            .flex_none(),
        )
}
