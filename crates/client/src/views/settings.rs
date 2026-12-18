//! Full-screen settings page, tabs on the left (F61): audio and microphone
//! ([`super::audio_settings`]), shortcuts ([`super::shortcuts`]),
//! appearance ([`super::appearance`]), profile ([`super::profile`]), about
//! ([`super::about`]); key capture (F100, F143); and a user's
//! profile (F24).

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
use super::{Ctx, about, appearance, audio_settings, profile, shortcuts, top_bar, window_controls};

/// Full page, over the whole window: plain theme background, tabs
/// and content on two panels.
pub(crate) fn page(settings: &SettingsView, ctx: &Ctx, cx: &App) -> AnyElement {
    let t = ctx.theme;
    let content = match settings {
        SettingsView::Audio(audio) => audio_settings::render(audio, ctx),
        SettingsView::Shortcuts(view) => shortcuts::render(view, ctx),
        SettingsView::Appearance(view) => appearance::render(view, ctx),
        SettingsView::Profile(view) => profile::render(view, ctx, cx),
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
            // Flex column, not block: a block container measures its children
            // under a "min-content" height, where the text is not wrapped and
            // the button row is entirely. `flex_none` stops the
            // content from shrinking when it overflows: it scrolls.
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

/// Tabs column, and the close button.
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

/// Title of a tab and its content, in a column.
pub(crate) fn section(title: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(heading(title.to_owned(), t))
}

/// Capture of the push-to-talk key (F100) or of a shortcut (F143):
/// the mouse buttons other than the left click, anywhere on the
/// page. The keyboard goes through
/// the root, which has the focus.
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

/// Key pressed during capture, as GPUI gives it. The "fn"
/// key is not a modifier: macOS reports it on the function
/// keys.
pub(crate) fn key_press(event: &KeyDownEvent) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: event.keystroke.key.clone(),
        modifiers: Modifiers::from_keys(held(&event.keystroke.modifiers)),
    })
}

/// Modifiers held according to GPUI (without "fn").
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

/// Modifiers held, as GPUI gives them (the "fn" key is not
/// one: macOS reports it on the function keys). The model
/// decides what they are worth during capture.
pub(crate) fn held_modifiers(event: &ModifiersChangedEvent) -> Intent {
    Intent::ModifiersChanged(held(&event.modifiers))
}

/// Button that opens the system settings where to allow reading
/// the keys, when the system refused it and knows how to open it (F103).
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

/// User profile: local volume (F24), microphone muted by an admin
/// (F109) and, for an admin, voice moderation (F108, F110, F111).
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
