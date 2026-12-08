//! Accueil (F150, F151, F153) : récap « À lire », serveurs injoignables et
//! cartes des « Serveurs les plus actifs ». Tout est calculé par
//! `client-core` ; cette vue ne fait que dessiner. À gauche, à la place de
//! la colonne des canaux, le panneau du bas (vocal, partage émis, micro,
//! casque, réglages) reste à portée.

use disvoice_client_core::app::{AppView, HomeCardView, HomeView, Intent, ReadingView};
use disvoice_client_core::i18n::{HomeLabel, Lang};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::widgets::caption;
use super::{Ctx, user_panel};
use crate::theme;

/// Écran d'accueil, quand au moins un serveur est dans la barre.
pub(crate) fn render(home: &HomeView, view: &AppView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .size_full()
        .child(
            div()
                .flex()
                .flex_col()
                .justify_end()
                .w(px(240.))
                .h_full()
                .flex_shrink_0()
                .bg(rgb(theme::CHANNELS_BG))
                .child(user_panel::render(None, view, ctx)),
        )
        .child(page(home, ctx))
}

/// Récap et cartes, centrés et défilants.
fn page(home: &HomeView, ctx: &Ctx) -> Div {
    let column = div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .max_w(px(720.))
        .child(
            div()
                .text_xl()
                .text_color(rgb(theme::TEXT))
                .child(HomeLabel::ToRead.text(ctx.lang)),
        )
        .child(reading(home.reading, ctx.lang))
        .children(home.unreachable.as_ref().map(|text| {
            div()
                .text_sm()
                .text_color(rgb(theme::MUTED))
                .child(SharedString::from(text.clone()))
        }))
        .children(cards(&home.cards, ctx));
    div().flex().flex_1().min_w_0().h_full().child(
        div()
            .id("home-page")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p_8()
            .overflow_y_scroll()
            .child(column),
    )
}

/// Récap « À lire » (F151) : quatre chiffres, ou « Tout est lu ».
fn reading(reading: ReadingView, lang: Lang) -> Div {
    match reading {
        ReadingView::AllRead => div()
            .text_color(rgb(theme::MUTED))
            .child(HomeLabel::AllRead.text(lang)),
        ReadingView::Figures {
            active_servers,
            unread,
            everyone_mentions,
            personal_mentions,
        } => div()
            .flex()
            .gap_3()
            .child(figure(active_servers, HomeLabel::ActiveServers.text(lang)))
            .child(figure(unread, HomeLabel::UnreadMessages.text(lang)))
            .child(figure(
                everyone_mentions,
                HomeLabel::EveryoneMentions.text(lang),
            ))
            .child(figure(
                personal_mentions,
                HomeLabel::PersonalMentions.text(lang),
            )),
    }
}

/// Un chiffre du récap, avec son libellé.
fn figure(value: u64, label: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_1()
        .p_3()
        .rounded_md()
        .bg(rgb(theme::INPUT_BG))
        .child(
            div()
                .text_xl()
                .text_color(rgb(theme::TEXT))
                .child(SharedString::from(value.to_string())),
        )
        .child(caption(label))
}

/// « Serveurs les plus actifs » (F153), s'il y en a.
fn cards(cards: &[HomeCardView], ctx: &Ctx) -> Option<Div> {
    if cards.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .mt_4()
            .child(
                div()
                    .text_color(rgb(theme::TEXT))
                    .child(HomeLabel::MostActive.text(ctx.lang)),
            )
            .children(cards.iter().map(|card| card_view(card, ctx))),
    )
}

/// Carte d'un serveur : nom, non-lus, mentions, présence en vocal ; un
/// clic l'ouvre (F153).
fn card_view(card: &HomeCardView, ctx: &Ctx) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("home-card-{}", card.server)))
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(rgb(theme::CHANNELS_BG))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(theme::HOVER_BG)))
        .child(
            div()
                .flex()
                .justify_between()
                .child(
                    div()
                        .text_color(rgb(theme::TEXT))
                        .child(SharedString::from(card.name.clone())),
                )
                .children(card.in_voice.as_ref().map(|text| {
                    div()
                        .text_sm()
                        .text_color(rgb(theme::ONLINE))
                        .child(SharedString::from(text.clone()))
                })),
        )
        .child(
            div()
                .flex()
                .gap_4()
                .child(card_figure(card.unread, HomeLabel::UnreadMessages, ctx))
                .child(card_figure(
                    card.personal_mentions,
                    HomeLabel::PersonalMentions,
                    ctx,
                ))
                .child(card_figure(
                    card.everyone_mentions,
                    HomeLabel::EveryoneMentions,
                    ctx,
                )),
        )
        .on_click(ctx.intents.on_click(Intent::OpenHomeCard(card.server)))
}

/// Chiffre d'une carte : « 3 Messages non lus ».
fn card_figure(value: u64, label: HomeLabel, ctx: &Ctx) -> Div {
    div()
        .flex()
        .gap_1()
        .text_sm()
        .child(
            div()
                .text_color(rgb(theme::TEXT))
                .child(SharedString::from(value.to_string())),
        )
        .child(
            div()
                .text_color(rgb(theme::MUTED))
                .child(label.text(ctx.lang)),
        )
}
