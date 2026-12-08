//! Panneau en bas de la colonne des canaux : canal vocal actif et état de
//! la liaison (F07), raccrocher, partage d'écran (« Partager » F117, F129 ;
//! indicateur permanent et « Arrêter » F122, F124, F125), micro et casque
//! en icônes (F21, F139), et l'engrenage de la page de réglages (F61).
//! Aussi dessiné sur l'accueil (F150), sans pseudo ni rôle : il n'y a pas
//! de serveur affiché.

use disvoice_client_core::app::{
    AppView, ControlsView, Intent, SendingView, ServerView, ShareIntent, ShareView, VoiceBarView,
    VoiceIcon, VoiceLinkView,
};
use disvoice_client_core::i18n::{CommonLabel, ShareLabel, VoiceLabel};
use gpui::{
    Div, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::{caption, error_text, icon_button};
use crate::icons;
use crate::tooltip::Tooltip;

/// Panneau complet ; `server` est le serveur affiché, dont le pseudo et le
/// rôle sont montrés (aucun sur l'accueil).
pub(crate) fn render(server: Option<&ServerView>, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.md)
        .m(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.card)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.raised)
        .children(view.voice.as_ref().map(|voice| voice_bar(voice, ctx)))
        .children(share_bar(&view.share, ctx))
        .child(identity_row(server, &view.controls, ctx))
}

/// Canal vocal actif, sur n'importe quel serveur (F07).
fn voice_bar(voice: &VoiceBarView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let color = match voice.link {
        VoiceLinkView::Connected => t.color.online_text,
        VoiceLinkView::Connecting | VoiceLinkView::Reconnecting => t.color.pending_ink,
        VoiceLinkView::Unreachable => t.color.danger_text,
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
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
                        .child(SharedString::from(voice.status.clone())),
                )
                .child(caption(voice.place.clone(), t).truncate()),
        )
        .child(danger_chip(
            "hang-up",
            VoiceLabel::HangUp.text(ctx.lang),
            ctx.intents.on_click(Intent::LeaveVoice),
            t,
        ))
}

/// « Partager », ou l'indicateur du partage émis tant qu'il dure.
fn share_bar(share: &ShareView, ctx: &Ctx) -> Option<Div> {
    if let Some(sending) = &share.sending {
        return Some(sending_bar(sending, ctx));
    }
    let button = share.button.as_ref()?;
    let on_click = button
        .enabled
        .then(|| ctx.intents.on_click(Intent::Share(ShareIntent::Open)));
    Some(
        div().flex().child(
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
        .justify_between()
        .gap(t.space.md)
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
                        .child(SharedString::from(sending.label.clone())),
                )
                .children(sending.silent.clone().map(|text| caption(text, t)))
                .children(error_text(sending.error.as_ref(), t)),
        )
        .child(danger_chip(
            "share-stop",
            ShareLabel::Stop.text(ctx.lang),
            ctx.intents.on_click(Intent::Share(ShareIntent::Stop)),
            t,
        ))
}

/// Pseudo et rôle du serveur affiché, boutons micro et casque (F21,
/// F139).
fn identity_row(server: Option<&ServerView>, controls: &ControlsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .children(server.map(|server| {
                    div()
                        .text_size(t.text.md)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(server.me.clone()))
                }))
                .children(server.map(|server| caption(server.role.clone(), t))),
        )
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .child(mute_button(
                    "mic",
                    controls.mic_icon,
                    controls.mic_muted,
                    &controls.mic_hint,
                    (!controls.server_muted).then_some(Intent::ToggleMic),
                    ctx,
                ))
                .child(mute_button(
                    "deafen",
                    controls.deafen_icon,
                    controls.deafened,
                    &controls.deafen_hint,
                    Some(Intent::ToggleDeafen),
                    ctx,
                ))
                .child(settings_gear(ctx)),
        )
}

/// Bouton micro ou casque (F139) : une icône sans texte ; rouge quand il
/// est coupé, inactif sans `intent` (micro coupé par un admin).
fn mute_button(
    id: &'static str,
    icon: VoiceIcon,
    muted: bool,
    hint: &str,
    intent: Option<Intent>,
    ctx: &Ctx,
) -> impl IntoElement {
    let on_click = intent.map(|intent| ctx.intents.on_click(intent));
    icon_button(id, icons::path(icon), muted, on_click, ctx.theme)
        .tooltip(Tooltip::text(hint.to_owned()))
}

/// Engrenage : ouvre la page de réglages (F61).
fn settings_gear(ctx: &Ctx) -> impl IntoElement {
    chip(
        "settings",
        "\u{2699}",
        false,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
        ctx.theme,
    )
    .tooltip(Tooltip::text(CommonLabel::Settings.text(ctx.lang)))
}
