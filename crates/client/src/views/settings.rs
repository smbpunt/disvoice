//! Page de réglages en plein écran, onglets à gauche (F61) : audio et micro
//! ([`super::audio_settings`]), raccourcis ([`super::shortcuts`]),
//! apparence ([`super::appearance`]), identité (F63), à propos
//! ([`super::about`]) ; saisie d'une touche (F100, F143) ; et fiche d'un
//! utilisateur (F24).

use disvoice_client_core::MouseButton;
use disvoice_client_core::app::{
    Intent, KeyPress, ModifierKey, Modifiers, SettingsTab, SettingsView, UserCardView,
};
use disvoice_client_core::i18n::{CommonLabel, SettingsPageLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, MouseButton as GpuiButton, NavigationDirection, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::modals::{buttons, card};
use super::slider::slider;
use super::widgets::{ButtonKind, button, caption, heading, panel};
use super::{
    Ctx, about, appearance, audio_settings, identity, shortcuts, top_bar, window_controls,
};

/// Page complète, par-dessus toute la fenêtre : fond uni du thème, onglets
/// et contenu sur deux panneaux.
pub(crate) fn page(settings: &SettingsView, ctx: &Ctx, cx: &App) -> AnyElement {
    let t = ctx.theme;
    let content = match settings {
        SettingsView::Audio(audio) => audio_settings::render(audio, ctx),
        SettingsView::Shortcuts(view) => shortcuts::render(view, ctx),
        SettingsView::Appearance(view) => appearance::render(view, ctx),
        SettingsView::Identity(view) => identity::render(view, ctx, cx),
        SettingsView::About(view) => about::render(view, ctx),
    };
    // Where the client draws the title bar, the page leaves its height
    // free: the strip that stands for it there moves the window and
    // carries its buttons (F228).
    let top = if window_controls::DRAWN {
        top_bar::height(t)
    } else {
        t.space.md
    };
    let page = div()
        .id("settings-page")
        .absolute()
        .inset_0()
        .flex()
        .gap(t.space.md)
        .px(t.space.md)
        .pb(t.space.md)
        .pt(top)
        .bg(t.color.background)
        .text_color(t.color.text)
        .occlude();
    let capturing = matches!(settings, SettingsView::Shortcuts(view) if view.capturing());
    page.when(capturing, |page| capture_mouse(page, ctx))
        .child(tabs(settings.tab(), ctx))
        .child(
            // Colonne flex, et non bloc : un conteneur bloc mesure ses enfants
            // sous une hauteur « min-content », où le texte n'est pas replié et
            // la rangée de boutons l'est entièrement. `flex_none` empêche le
            // contenu de rétrécir quand il dépasse : on fait défiler.
            panel(t).flex().flex_1().min_w_0().h_full().child(
                div()
                    .id("settings-content")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .px(t.space.x5l)
                    .py(t.space.x4l)
                    .child(content.flex_none().max_w(t.size.settings_page)),
            ),
        )
        .into_any_element()
}

/// Colonne des onglets, et le bouton de fermeture.
fn tabs(current: SettingsTab, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hover = t.color.hover;
    panel(t)
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .w(t.size.settings_column)
        .h_full()
        .flex_shrink_0()
        .p(t.space.x2l)
        .child(
            caption(SettingsPageLabel::Title.text(ctx.lang), t)
                .font_weight(t.weight.semibold)
                .px(t.space.md)
                .mb(t.space.xs),
        )
        .children(SettingsTab::ALL.into_iter().map(|tab| {
            let open = tab == current;
            div()
                .id(SharedString::from(format!("settings-tab-{tab:?}")))
                .px(t.space.md)
                .py(t.space.sm)
                .rounded(t.radius.md)
                .cursor_pointer()
                .text_size(t.text.md)
                .font_weight(if open {
                    t.weight.semibold
                } else {
                    t.weight.medium
                })
                .text_color(if open {
                    t.color.text
                } else {
                    t.color.secondary
                })
                .when(open, |row| row.bg(t.color.selected))
                .hover(move |style| style.bg(hover))
                .child(tab.text(ctx.lang))
                .on_click(ctx.intents.on_click(Intent::ShowSettingsTab(tab)))
        }))
        .child(div().flex_1())
        .child(button(
            "close-settings",
            SettingsPageLabel::CloseWithEscape.text(ctx.lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        ))
}

/// Titre d'un onglet et son contenu, en colonne.
pub(crate) fn section(title: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(heading(title.to_owned(), t))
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
    ctx: &Ctx,
) -> Option<impl IntoElement> {
    let url = disvoice_platform::input::permission_settings_url().filter(|_| shown)?;
    Some(div().child(button(
        id,
        SettingsPageLabel::OpenSystemSettings.text(ctx.lang),
        ButtonKind::Secondary,
        Some(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(url)),
        ctx.theme,
    )))
}

/// Fiche d'un utilisateur : volume local (F24), micro coupé par un admin
/// (F109) et, pour un admin, la modération vocale (F108, F110, F111).
pub(crate) fn user_card(user: &UserCardView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let body = match &user.volume {
        Some(volume) => slider(volume, "user-volume", ctx.intents, t),
        None => div()
            .text_size(t.text.sm)
            .text_color(t.color.muted)
            .child(SettingsPageLabel::OwnCard.text(ctx.lang)),
    };
    card(&user.nickname, t)
        .child(body)
        .children(super::moderation::render(user, ctx))
        .child(buttons(t).child(button(
            "close-user",
            CommonLabel::Close.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        )))
}
