//! Page de réglages en plein écran, onglets à gauche (F61) : audio et micro
//! ([`super::audio_settings`]), raccourcis ([`super::shortcuts`]),
//! apparence ([`super::appearance`]), identité (F63), à propos
//! ([`super::about`]) ; saisie d'une touche (F100, F143) ; et fiche d'un
//! utilisateur (F24).

use disvoice_client_core::MouseButton;
use disvoice_client_core::app::{
    Intent, KeyPress, ModifierKey, Modifiers, SettingsTab, SettingsView, UserCardView,
};
use disvoice_client_core::i18n::{CommonLabel, Lang, SettingsPageLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, MouseButton as GpuiButton, NavigationDirection, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
};

use super::controls::slider;
use super::modals::{buttons, card};
use super::widgets::{ButtonKind, button, caption};
use super::{Ctx, about, appearance, audio_settings, identity, shortcuts};
use crate::theme;

/// Page complète, par-dessus toute la fenêtre.
pub(crate) fn page(settings: &SettingsView, ctx: &Ctx, cx: &App) -> AnyElement {
    let content = match settings {
        SettingsView::Audio(audio) => audio_settings::render(audio, ctx),
        SettingsView::Shortcuts(view) => shortcuts::render(view, ctx),
        SettingsView::Appearance(view) => appearance::render(view, ctx),
        SettingsView::Identity(view) => identity::render(view, ctx, cx),
        SettingsView::About(view) => about::render(view, ctx),
    };
    let page = div()
        .id("settings-page")
        .absolute()
        .inset_0()
        .flex()
        .bg(rgb(theme::CHAT_BG))
        .text_color(rgb(theme::TEXT))
        .occlude();
    let capturing = matches!(settings, SettingsView::Shortcuts(view) if view.capturing());
    page.when(capturing, |page| capture_mouse(page, ctx))
        .child(tabs(settings.tab(), ctx))
        .child(
            // Colonne flex, et non bloc : un conteneur bloc mesure ses enfants
            // sous une hauteur « min-content », où le texte n'est pas replié et
            // la rangée de boutons l'est entièrement. `flex_none` empêche le
            // contenu de rétrécir quand il dépasse : on fait défiler.
            div()
                .id("settings-content")
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .px_8()
                .py_6()
                .child(content.flex_none().max_w(px(760.))),
        )
        .into_any_element()
}

/// Colonne des onglets, et le bouton de fermeture.
fn tabs(current: SettingsTab, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(220.))
        .h_full()
        .flex_shrink_0()
        .p_4()
        .bg(rgb(theme::CHANNELS_BG))
        .child(
            caption(SettingsPageLabel::Title.text(ctx.lang))
                .px_2()
                .mb_1(),
        )
        .children(SettingsTab::ALL.into_iter().map(|tab| {
            div()
                .id(SharedString::from(format!("settings-tab-{tab:?}")))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_color(rgb(if tab == current {
                    theme::TEXT
                } else {
                    theme::MUTED
                }))
                .when(tab == current, |row| row.bg(rgb(theme::HOVER_BG)))
                .hover(|style| style.bg(rgb(theme::HOVER_BG)))
                .child(tab.text(ctx.lang))
                .on_click(ctx.intents.on_click(Intent::ShowSettingsTab(tab)))
        }))
        .child(div().flex_1())
        .child(button(
            "close-settings",
            SettingsPageLabel::CloseWithEscape.text(ctx.lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        ))
}

/// Titre d'un onglet et son contenu, en colonne.
pub(crate) fn section(title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(div().text_xl().child(SharedString::from(title.to_owned())))
}

/// Saisie de la touche de push-to-talk (F100) ou d'un raccourci (F143) :
/// les boutons de souris autres que le clic gauche, n'importe où sur la
/// page. Le clavier passe par
/// la racine, qui a le focus.
fn capture_mouse(page: Stateful<Div>, ctx: &Ctx) -> Stateful<Div> {
    let buttons = [
        (GpuiButton::Right, MouseButton::Right),
        (GpuiButton::Middle, MouseButton::Middle),
        (
            GpuiButton::Navigate(NavigationDirection::Back),
            MouseButton::Back,
        ),
        (
            GpuiButton::Navigate(NavigationDirection::Forward),
            MouseButton::Forward,
        ),
    ];
    buttons
        .into_iter()
        .fold(page, |page, (gpui_button, button)| {
            let intents = ctx.intents.clone();
            page.on_mouse_down(gpui_button, move |event, _, cx| {
                cx.stop_propagation();
                let modifiers = Modifiers::from_keys(held(&event.modifiers));
                intents.send(Intent::CaptureMouse(button, modifiers));
            })
        })
}

/// Touche appuyée pendant la saisie, telle que GPUI la donne. La touche
/// « fn » n'est pas un modificateur : macOS la signale sur les touches de
/// fonction.
pub(crate) fn key_press(event: &KeyDownEvent) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: event.keystroke.key.clone(),
        modifiers: Modifiers::from_keys(held(&event.keystroke.modifiers)),
    })
}

/// Modificateurs tenus d'après GPUI (sans « fn »).
fn held(modifiers: &gpui::Modifiers) -> Vec<ModifierKey> {
    [
        (modifiers.control, ModifierKey::Control),
        (modifiers.alt, ModifierKey::Alt),
        (modifiers.shift, ModifierKey::Shift),
        (modifiers.platform, ModifierKey::Command),
    ]
    .into_iter()
    .filter_map(|(down, key)| down.then_some(key))
    .collect()
}

/// Modificateurs tenus, tels que GPUI les donne (la touche « fn » n'en
/// est pas un : macOS la signale sur les touches de fonction). Le modèle
/// décide de ce qu'ils valent pendant la saisie.
pub(crate) fn held_modifiers(event: &ModifiersChangedEvent) -> Intent {
    Intent::ModifiersChanged(held(&event.modifiers))
}

/// Bouton qui ouvre les réglages du système où autoriser la lecture des
/// touches, quand le système l'a refusée et sait l'ouvrir (F103).
pub(crate) fn system_settings(
    id: &'static str,
    shown: bool,
    lang: Lang,
) -> Option<impl IntoElement> {
    let url = disvoice_platform::input::permission_settings_url().filter(|_| shown)?;
    Some(div().child(button(
        id,
        SettingsPageLabel::OpenSystemSettings.text(lang),
        ButtonKind::Secondary,
        Some(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(url)),
    )))
}

/// Fiche d'un utilisateur : volume local (F24), micro coupé par un admin
/// (F109) et, pour un admin, la modération vocale (F108, F110, F111).
pub(crate) fn user_card(user: &UserCardView, ctx: &Ctx) -> Div {
    let body = match &user.volume {
        Some(volume) => slider(volume, "user-volume", ctx.intents),
        None => div()
            .text_sm()
            .text_color(rgb(theme::MUTED))
            .child(SettingsPageLabel::OwnCard.text(ctx.lang)),
    };
    card(&user.nickname)
        .child(body)
        .children(super::moderation::render(user, ctx))
        .child(buttons().child(button(
            "close-user",
            CommonLabel::Close.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}
