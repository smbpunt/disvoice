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
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _, div,
    px, rgb, svg,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::{caption, error_text};
use crate::tooltip::Tooltip;
use crate::{icons, theme};
use gpui::StatefulInteractiveElement as _;

/// Panneau complet ; `server` est le serveur affiché, dont le pseudo et le
/// rôle sont montrés (aucun sur l'accueil).
pub(crate) fn render(server: Option<&ServerView>, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .bg(rgb(theme::SERVERS_BG))
        .children(view.voice.as_ref().map(|voice| voice_bar(voice, ctx)))
        .children(share_bar(&view.share, ctx))
        .child(identity_row(server, &view.controls, ctx))
}

/// Canal vocal actif, sur n'importe quel serveur (F07).
fn voice_bar(voice: &VoiceBarView, ctx: &Ctx) -> Div {
    let color = match voice.link {
        VoiceLinkView::Connected => theme::ONLINE,
        VoiceLinkView::Connecting | VoiceLinkView::Reconnecting => theme::PENDING,
        VoiceLinkView::Unreachable => theme::DANGER,
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(color))
                        .child(SharedString::from(voice.status.clone())),
                )
                .child(caption(voice.place.clone()).truncate()),
        )
        .child(danger_chip(
            "hang-up",
            VoiceLabel::HangUp.text(ctx.lang),
            ctx.intents.on_click(Intent::LeaveVoice),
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
            )
            .tooltip(Tooltip::text(button.hint.clone())),
        ),
    )
}

/// Indicateur permanent : ce qui est partagé, « sans son » (F122), le
/// problème en cours (F125), et « Arrêter ».
fn sending_bar(sending: &SendingView, ctx: &Ctx) -> Div {
    let color = if sending.live {
        theme::ONLINE
    } else {
        theme::PENDING
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(color))
                        .child(SharedString::from(sending.label.clone())),
                )
                .children(sending.silent.clone().map(caption))
                .children(error_text(sending.error.as_ref())),
        )
        .child(danger_chip(
            "share-stop",
            ShareLabel::Stop.text(ctx.lang),
            ctx.intents.on_click(Intent::Share(ShareIntent::Stop)),
        ))
}

/// Pseudo et rôle du serveur affiché, boutons micro et casque (F21,
/// F139).
fn identity_row(server: Option<&ServerView>, controls: &ControlsView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .children(server.map(|server| {
                    div()
                        .text_sm()
                        .text_color(rgb(theme::TEXT))
                        .truncate()
                        .child(SharedString::from(server.me.clone()))
                }))
                .children(server.map(|server| caption(server.role.clone()))),
        )
        .child(
            div()
                .flex()
                .gap_1()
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

/// Bouton micro ou casque (F139) : une icône sans texte, sur le fond et
/// avec les marges des autres boutons du panneau ; fond rouge quand il est
/// coupé, inactif sans `intent` (micro coupé par un admin).
fn mute_button(
    id: &'static str,
    icon: VoiceIcon,
    muted: bool,
    hint: &str,
    intent: Option<Intent>,
    ctx: &Ctx,
) -> impl IntoElement {
    let button = div()
        .id(id)
        .px_2()
        .py(px(2.))
        .rounded_md()
        .bg(rgb(if muted {
            theme::DANGER
        } else {
            theme::HOVER_BG
        }))
        .child(
            svg()
                .path(icons::path(icon))
                .size(px(16.))
                .text_color(rgb(theme::TEXT)),
        );
    let button = match intent {
        Some(intent) => button
            .cursor_pointer()
            .hover(|style| style.opacity(0.85))
            .on_click(ctx.intents.on_click(intent)),
        None => button.opacity(0.4),
    };
    button.tooltip(Tooltip::text(hint.to_owned()))
}

/// Engrenage : ouvre la page de réglages (F61).
fn settings_gear(ctx: &Ctx) -> impl IntoElement {
    chip(
        "settings",
        "\u{2699}",
        false,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
    )
    .tooltip(Tooltip::text(CommonLabel::Settings.text(ctx.lang)))
}
