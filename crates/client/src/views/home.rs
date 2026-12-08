//! Accueil (F150, F151, F153) : récap « À lire », serveurs injoignables et
//! cartes des « Serveurs les plus actifs ». Tout est calculé par
//! `client-core` ; cette vue ne fait que dessiner. À gauche, à la place de
//! la colonne des canaux, le panneau du bas (vocal, partage émis, micro,
//! casque, réglages) reste à portée.

use disvoice_client_core::app::{AppView, HomeCardView, HomeView, Intent, ReadingView};
use disvoice_client_core::i18n::HomeLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::{caption, card_surface, heading, panel};
use super::{Ctx, user_panel};
use crate::theme::Theme;

/// Écran d'accueil, quand au moins un serveur est dans la barre.
pub(crate) fn render(home: &HomeView, view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .gap(t.space.md)
        .size_full()
        .child(
            panel(t)
                .flex()
                .flex_col()
                .justify_end()
                .w(t.size.channels_column)
                .h_full()
                .flex_shrink_0()
                .child(user_panel::render(None, view, ctx)),
        )
        .child(page(home, ctx))
}

/// Récap et cartes, centrés et défilants.
fn page(home: &HomeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let column = div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .w_full()
        .max_w(t.size.page)
        .child(heading(HomeLabel::ToRead.text(ctx.lang), t))
        .child(reading(home.reading, ctx))
        .children(home.unreachable.as_ref().map(|text| {
            div()
                .text_size(t.text.sm)
                .text_color(t.color.muted)
                .child(SharedString::from(text.clone()))
        }))
        .children(cards(&home.cards, ctx));
    panel(t).flex().flex_1().min_w_0().h_full().child(
        div()
            .id("home-page")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p(t.space.x5l)
            .overflow_y_scroll()
            .child(column),
    )
}

/// Récap « À lire » (F151) : quatre chiffres, ou « Tout est lu ».
fn reading(reading: ReadingView, ctx: &Ctx) -> Div {
    let (t, lang) = (ctx.theme, ctx.lang);
    match reading {
        ReadingView::AllRead => div()
            .text_color(t.color.muted)
            .child(HomeLabel::AllRead.text(lang)),
        ReadingView::Figures {
            active_servers,
            unread,
            everyone_mentions,
            personal_mentions,
        } => div()
            .flex()
            .gap(t.space.xl)
            .child(figure(
                active_servers,
                HomeLabel::ActiveServers.text(lang),
                t,
            ))
            .child(figure(unread, HomeLabel::UnreadMessages.text(lang), t))
            .child(figure(
                everyone_mentions,
                HomeLabel::EveryoneMentions.text(lang),
                t,
            ))
            .child(figure(
                personal_mentions,
                HomeLabel::PersonalMentions.text(lang),
                t,
            )),
    }
}

/// Un chiffre du récap, avec son libellé.
fn figure(value: u64, label: &'static str, t: &Theme) -> Div {
    card_surface(t)
        .flex()
        .flex_col()
        .flex_1()
        .gap(t.space.xs)
        .p(t.space.x2l)
        .child(
            div()
                .text_size(t.text.title)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(value.to_string())),
        )
        .child(caption(label, t))
}

/// « Serveurs les plus actifs » (F153), s'il y en a.
fn cards(cards: &[HomeCardView], ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if cards.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(t.space.md)
            .mt(t.space.x2l)
            .child(
                div()
                    .text_size(t.text.lg)
                    .font_weight(t.weight.semibold)
                    .text_color(t.color.text)
                    .child(HomeLabel::MostActive.text(ctx.lang)),
            )
            .children(cards.iter().map(|card| card_view(card, ctx))),
    )
}

/// Carte d'un serveur : nom, non-lus, mentions, présence en vocal ; un
/// clic l'ouvre (F153).
fn card_view(card: &HomeCardView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.border_strong;
    card_surface(t)
        .id(SharedString::from(format!("home-card-{}", card.server)))
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.x2l)
        .cursor_pointer()
        .hover(move |style| style.border_color(hover))
        .child(
            div()
                .flex()
                .justify_between()
                .child(
                    div()
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .child(SharedString::from(card.name.clone())),
                )
                .children(card.in_voice.as_ref().map(|text| {
                    div()
                        .text_size(t.text.sm)
                        .text_color(t.color.online_text)
                        .child(SharedString::from(text.clone()))
                })),
        )
        .child(
            div()
                .flex()
                .gap(t.space.x2l)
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
    let t = ctx.theme;
    div()
        .flex()
        .gap(t.space.xs)
        .text_size(t.text.sm)
        .child(
            div()
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(value.to_string())),
        )
        .child(div().text_color(t.color.muted).child(label.text(ctx.lang)))
}
