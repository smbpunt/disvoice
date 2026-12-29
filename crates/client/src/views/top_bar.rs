//! Top row, title bar of the main window on every screen (F228): outside a
//! server, logo and « disvoice », « Accueil » and « Vos serveurs » tabs,
//! settings and my avatar (F164, R2); in an open server, the centred search
//! bar (F220). Then « ← Accueil », at the top of a server (F165). The
//! mock-up's notifications do not exist. What the row carries is decided
//! by the model; the window buttons and gestures are in `window_controls`.

use disvoice_client_core::app::{AppView, Intent, Monogram, NavTab, TitleBarView};
use disvoice_client_core::i18n::{CommonLabel, ServersLabel};
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, Window, div, svg,
};

use super::controls::{settings_gear, tab, tab_bar};
use super::widgets::{AvatarSize, Face, status_avatar};
use super::{Ctx, search_results, window_controls};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Top row: room for the system buttons on the left (macOS), what the
/// model puts there, the window buttons on the right (Windows). Whatever
/// can be clicked blocks the mouse (`occlude`): the rest of the row moves
/// the window.
pub(crate) fn render(view: &AppView, ctx: &Ctx, window: &Window, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let (content, centered) = match &view.title_bar {
        TitleBarView::Navigation(open) => (navigation(*open, view, ctx), None),
        TitleBarView::Search(_) => (div(), Some(search(ctx, cx))),
        TitleBarView::Blank => (div(), None),
    };
    // The Windows buttons are flush with the top right corner (F264): the
    // row has no padding, its content does.
    let row = div().id("title-bar");
    window_controls::window_gestures(row, ctx.title_zones)
        .relative()
        .flex()
        .flex_none()
        .w_full()
        .min_h(height(t))
        .children(window_controls::leading_space(window, t))
        .child(content.flex_1().min_w_0().px(t.space.x2l).py(t.space.md))
        .children(window_controls::buttons(window, ctx))
        .children(centered)
}

/// Height of the top row: a square button and its margins.
pub(crate) fn height(t: &Theme) -> Pixels {
    t.size.square_button + t.space.md * 2.
}

/// Over a modal window, its veil, the settings page or the share source
/// picker: a transparent strip in place of the top row, painted last. It
/// still moves the window and carries its buttons (F228), while the rest
/// of the row stays inactive under the veil. Only where the client draws
/// the title bar.
pub(crate) fn frame(window: &Window, ctx: &Ctx) -> Option<AnyElement> {
    window_controls::DRAWN.then(|| {
        let t = ctx.theme;
        let strip = div().id("title-bar-frame");
        window_controls::window_gestures(strip, ctx.title_zones)
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(height(t))
            .flex()
            .justify_end()
            .children(window_controls::buttons(window, ctx))
            .into_any_element()
    })
}

/// In an open server: the search bar, centred on the whole window rather
/// than between the system buttons (F220). The layer itself takes no
/// mouse event, so the row around the bar still moves the window.
fn search(ctx: &Ctx, cx: &App) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(div().occlude().child(search_results::bar(ctx, cx)))
}

/// Outside a server: logo, the `open` tab highlighted, settings and my
/// avatar.
fn navigation(open: NavTab, view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let lang = ctx.lang;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.x4l)
        .child(logo(ctx))
        .child(
            tab_bar(t)
                .occlude()
                .child(tab(
                    "tab-home",
                    ServersLabel::Home.text(lang),
                    open == NavTab::Home,
                    ctx.intents.on_click(Intent::OpenHome),
                    t,
                ))
                .child(tab(
                    "tab-servers",
                    ServersLabel::YourServers.text(lang),
                    open == NavTab::Servers,
                    ctx.intents.on_click(Intent::OpenServers),
                    t,
                )),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(t.space.md)
                .occlude()
                .child(settings_gear("top-settings", ctx))
                .children(
                    view.me
                        .as_ref()
                        .map(|monogram| my_avatar(monogram, view, ctx)),
                ),
        )
}

/// My avatar, after the gear (R2): my picture or my initials (F300) and
/// the badge of my status of the moment (F285); without action for now,
/// which is what its tooltip says.
fn my_avatar(monogram: &Monogram, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let face = Face::new(monogram, view.me_photo.as_ref());
    let size = AvatarSize::new(t.size.square_button, t.text.lg);
    status_avatar(face, view.my_status, size, ctx.pictures, t)
        .id("top-me")
        .tooltip(Tooltip::text(CommonLabel::ProfileSoon.text(ctx.lang)))
}

/// Application logo (F163): the bars in the text color, the
/// dot in the accent color, then "disvoice".
fn logo(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let mark = div()
        .relative()
        .size(t.size.logo)
        .child(
            svg()
                .absolute()
                .size(t.size.logo)
                .path(icons::LOGO_BARS)
                .text_color(t.color.text),
        )
        .child(
            svg()
                .absolute()
                .size(t.size.logo)
                .path(icons::LOGO_DOT)
                .text_color(t.color.accent),
        );
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(mark)
        .child(
            div()
                .text_size(t.text.title)
                .font_weight(t.weight.semibold)
                .child(CommonLabel::AppName.text(ctx.lang)),
        )
}

/// "← Accueil", at the top of the channels panel or of the screen of an
/// offline server (F165).
pub(crate) fn back_home(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.text;
    div()
        .id("back-home")
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.xs)
        .px(t.space.x2l)
        .pt(t.space.md)
        .text_size(t.text.sm)
        .text_color(t.color.muted)
        .cursor_pointer()
        .hover(move |style| style.text_color(hover))
        .child(
            svg()
                .size(t.size.icon_sm)
                .path(icons::CHEVRON_LEFT)
                .text_color(t.color.muted),
        )
        .child(ServersLabel::Home.text(ctx.lang))
        .on_click(ctx.intents.on_click(Intent::OpenHome))
}
