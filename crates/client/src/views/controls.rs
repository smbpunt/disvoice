//! Compact controls: chips (small choice buttons), tabs, toggle,
//! microphone and headset buttons, square button and settings gear. They
//! draw what the model computed and pass the clicks along; the
//! style comes from the theme. Sliders are in [`super::slider`].

use disvoice_client_core::MicLock;
use disvoice_client_core::app::{ControlsView, Intent, SettingToggleView, VoiceIcon};
use disvoice_client_core::i18n::CommonLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, svg,
};

use super::Ctx;
use super::widgets::{clickable, icon_button, keep_focus, raised};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::{TipSide, Tooltip};

/// Small borderless icon button of the composer and the file cards
/// (emoji, "+", "Show in folder"): the hint in its tooltip; the caller
/// adds its click.
pub(crate) fn tool_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    hint: &str,
    t: &Theme,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_none()
        .p(t.space.xs)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(|style| style.bg(t.color.hover))
        .child(
            svg()
                .path(icon)
                .size(t.size.icon_sm)
                .text_color(t.color.secondary),
        )
        .tooltip(Tooltip::text(hint.to_owned()))
}

/// Cross that takes away in one click what is kept nowhere else, or that one
/// puts back in a click (F571): `hint` in its tooltip.
pub(crate) fn cross(
    id: impl Into<ElementId>,
    hint: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    let button = tool_button(id, icons::REMOVE, hint, t)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .on_click(on_click);
    by_tab(button, t)
}

/// Chip: small button; `active` highlights it (solid button);
/// inactive without a handler.
pub(crate) fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, text, border) = if active {
        (c.solid, c.on_solid, c.solid)
    } else {
        (c.field, c.text, c.border_strong)
    };
    let base = div()
        .id(id.into())
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .child(label.into());
    clickable(base, on_click, t)
}

/// Bordered button that takes the keyboard, by Tab only: a press leaves it
/// where it is. Enter does what a click does.
pub(crate) fn by_tab(button: Stateful<Div>, t: &Theme) -> Stateful<Div> {
    let ring = t.color.accent;
    button
        .tab_index(0)
        .focus(move |style| style.border_color(ring))
        .on_mouse_down(MouseButton::Left, keep_focus)
}

/// Chip for an action that takes away (delete, ban, turn off).
pub(crate) fn danger_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    chip(id, label, false, Some(on_click), t)
        .bg(t.color.danger)
        .border_color(t.color.danger)
        .text_color(t.color.on_danger)
}

/// Tab bar: tabs side by side in a translucent frame.
pub(crate) fn tab_bar(t: &Theme) -> Div {
    div()
        .flex()
        .gap(t.space.xs)
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
}

/// Tab of a bar; the open tab is solid.
pub(crate) fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let hover = c.hover;
    div()
        .id(id.into())
        .px(t.space.x2l)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .text_size(t.text.md)
        .cursor_pointer()
        .map(|tab| {
            if active {
                tab.bg(c.solid)
                    .text_color(c.on_solid)
                    .font_weight(t.weight.semibold)
            } else {
                tab.text_color(c.secondary)
                    .font_weight(t.weight.medium)
                    .hover(move |style| style.bg(hover))
            }
        })
        .child(label.into())
        .on_click(on_click)
}

/// Toggle with its label.
pub(crate) fn toggle(
    id: impl Into<ElementId>,
    label: &str,
    on: bool,
    intent: Intent,
    ctx: &Ctx,
) -> impl IntoElement {
    switch(id.into(), label, on, ctx.theme)
        .cursor_pointer()
        .on_click(ctx.intents.on_click(intent))
}

/// Toggle that cannot be clicked, dimmed (F129 extended).
pub(crate) fn toggle_disabled(
    id: impl Into<ElementId>,
    label: &str,
    on: bool,
    t: &Theme,
) -> impl IntoElement {
    switch(id.into(), label, on, t).opacity(t.opacity.disabled)
}

/// A setting the system may not allow: greyed, its note under it.
pub(crate) fn setting(id: &'static str, view: &SettingToggleView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let note = view.note.as_ref().map(|note| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.secondary)
            .child(SharedString::from(note.clone()))
    });
    let row = div().flex().flex_col().gap(t.space.xs);
    if view.enabled {
        row.child(toggle(id, &view.label, view.on, view.intent.clone(), ctx))
    } else {
        row.child(toggle_disabled(id, &view.label, view.on, t))
    }
    .children(note)
}

/// The switch and its label.
fn switch(id: ElementId, label: &str, on: bool, t: &Theme) -> Stateful<Div> {
    let (width, height) = t.size.switch;
    let knob = height - t.space.xs;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .when(on, |track| track.justify_end())
                .w(width)
                .h(height)
                .px(t.space.hair)
                .rounded_full()
                .bg(if on { t.color.accent } else { t.color.selected })
                .child(
                    div()
                        .size(knob)
                        .rounded_full()
                        .bg(if on {
                            t.color.on_accent
                        } else {
                            t.color.knob_off
                        })
                        .shadow(t.shadow.card.clone()),
                ),
        )
        .child(SharedString::from(label.to_owned()))
}

/// Microphone and headset buttons (F21, F139), side by side; `place` tells
/// their identifiers apart from one panel to another. While nobody hears
/// me, the microphone button blinks between the red of a muted microphone
/// and its colour at rest, with the text just above it (F445); where I only
/// listen, it is greyed (F605).
pub(crate) fn mute_buttons(place: &str, controls: &ControlsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let alert = controls.unheard.as_ref();
    let listens = controls.mic_lock == Some(MicLock::ListenOnly);
    let red = alert.map_or(controls.mic_muted && !listens, |alert| alert.lit);
    div()
        .relative()
        .flex()
        .gap(t.space.xs)
        .children(alert.map(|alert| unheard_text(&alert.text, t)))
        .child(
            mute_button(
                SharedString::from(format!("{place}-mic")),
                controls.mic_icon,
                red,
                &controls.mic_hint,
                controls.mic_lock.is_none().then_some(Intent::ToggleMic),
                ctx,
            )
            .when(listens, |mic| mic.opacity(t.opacity.disabled)),
        )
        .child(mute_button(
            SharedString::from(format!("{place}-deafen")),
            controls.deafen_icon,
            controls.deafened,
            &controls.deafen_hint,
            Some(Intent::ToggleDeafen),
            ctx,
        ))
}

/// "On ne vous entend pas", floating above the buttons: it takes no room in
/// the row, so that the button to click does not move when it comes or goes.
fn unheard_text(text: &str, t: &Theme) -> Div {
    raised(t)
        .absolute()
        .bottom_full()
        .right_0()
        .mb(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .whitespace_nowrap()
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .text_color(t.color.alert_text)
        .child(SharedString::from(text.to_owned()))
}

/// Microphone or headset button (F139): an icon without text, on a red ground
/// if `red`; inactive without `intent` (microphone muted by an admin, or where
/// I only listen).
fn mute_button(
    id: SharedString,
    icon: VoiceIcon,
    red: bool,
    hint: &str,
    intent: Option<Intent>,
    ctx: &Ctx,
) -> Stateful<Div> {
    let on_click = intent.map(|intent| ctx.intents.on_click(intent));
    icon_button(id, icons::path(icon), red, on_click, ctx.theme)
        .tooltip(Tooltip::text(hint.to_owned()))
}

/// Square button of the mockup (R2, R3): icon drawn on the background of the
/// panel, light border. Without `intent`, it does nothing: no hand nor
/// hover, and its tooltip (`hint`) says so.
pub(crate) fn square_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    (hint, side): (&str, TipSide),
    intent: Option<Intent>,
    ctx: &Ctx,
) -> Stateful<Div> {
    let t = ctx.theme;
    let base = div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.size.square_button)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.panel)
        .child(
            svg()
                .path(icon)
                .size(t.size.square_icon)
                .text_color(t.color.text),
        )
        .tooltip(Tooltip::on(side, hint.to_owned()));
    match intent {
        Some(intent) => {
            let hover = t.color.hover;
            base.cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(ctx.intents.on_click(intent))
        }
        None => base,
    }
}

/// Icon and text button tinted with the accent, like the voice channel one
/// is in in the channels column: it stands out from the panel in light
/// as in dark (R7). It keeps its size when room is short.
pub(crate) fn accent_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: &str,
    intent: Intent,
    ctx: &Ctx,
) -> Stateful<Div> {
    let t = ctx.theme;
    let c = &t.color;
    let base = div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(c.accent)
        .bg(c.accent_soft)
        .text_color(c.accent_ink)
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(svg().path(icon).size(t.size.icon).text_color(c.accent_ink))
        .child(SharedString::from(label.to_owned()));
    clickable(base, Some(ctx.intents.on_click(intent)), t)
}

/// Gear of the top bar: opens the settings page (F61, F164).
pub(crate) fn settings_gear(id: &'static str, ctx: &Ctx) -> impl IntoElement {
    square_button(
        id,
        icons::SETTINGS,
        (CommonLabel::Settings.text(ctx.lang), TipSide::Below),
        Some(Intent::OpenSettings),
        ctx,
    )
}

/// Gear of the user panel, at the size of the neighbouring microphone and
/// headset buttons: opens the settings page (F61).
pub(crate) fn small_settings_gear(id: &'static str, ctx: &Ctx) -> impl IntoElement {
    icon_button(
        id,
        icons::SETTINGS,
        false,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
        ctx.theme,
    )
    .tooltip(Tooltip::text(CommonLabel::Settings.text(ctx.lang)))
}
