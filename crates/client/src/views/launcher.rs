//! Launcher of the shares (F448 to F455), over the window: its tabs, the large
//! preview, then the sources to choose from or the settings, and the buttons.
//! Everything it shows and sends is computed by `client-core`; the image of the
//! preview is painted by the layer above ([`super::viewer`]), at the place left
//! here.

mod sources;

use disvoice_client_core::app::{
    Intent, LauncherBodyView, LauncherButtonView, LauncherIntent, LauncherPreviewView,
    LauncherSettingsView, LauncherSoundView, LauncherTabView, LauncherView,
};
use disvoice_client_core::i18n::{CommonLabel, LauncherLabel};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

pub(crate) use sources::Thumbnails;

use super::Ctx;
use super::controls::{tab, tab_bar, toggle, toggle_disabled};
use super::select::select;
use super::top_bar;
use super::widgets::{ButtonKind, button, caption, error_text, raised};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Scrim and card; a click on the scrim closes the launcher.
pub(crate) fn render(view: &LauncherView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let margin = top_bar::height(t);
    div()
        .id("launcher")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .py(margin)
        .px(t.space.md)
        .bg(t.color.overlay)
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, _| {
            intents.send(Intent::Launcher(LauncherIntent::Close));
        })
        .child(card(view, ctx).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
        .into_any_element()
}

fn card(view: &LauncherView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    raised(t)
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .w(t.launcher.width)
        .max_w_full()
        .h(t.launcher.height)
        .max_h_full()
        .p(t.space.x2l)
        .text_color(t.color.text)
        .child(header(view, ctx))
        .child(preview(&view.preview, ctx))
        .child(
            div()
                .flex_none()
                .h(t.launcher.body)
                .child(body(&view.body, ctx)),
        )
        .child(footer(view, ctx))
}

/// Title and tabs.
fn header(view: &LauncherView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(
            div()
                .text_size(t.text.xl)
                .font_weight(t.weight.semibold)
                .child(LauncherLabel::Title.text(ctx.lang)),
        )
        .child(tab_bar(t).children(view.tabs.iter().map(|tab| source_tab(tab, ctx))))
}

/// A greyed tab stays there and says why (F448, F469).
fn source_tab(view: &LauncherTabView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let id = SharedString::from(format!("launcher-tab-{:?}", view.tab));
    let Some(reason) = &view.blocked else {
        let show = Intent::Launcher(LauncherIntent::ShowTab(view.tab));
        let on_click = ctx.intents.on_click(show);
        return tab(id, view.label.clone(), view.shown, on_click, t);
    };
    div()
        .id(id)
        .px(t.space.x2l)
        .py(t.space.sm)
        .text_size(t.text.md)
        .text_color(t.color.secondary)
        .font_weight(t.weight.medium)
        .opacity(t.opacity.disabled)
        .child(SharedString::from(view.label.clone()))
        .tooltip(Tooltip::text(reason.clone()))
}

/// Large preview: the place of its image, or why there is none.
fn preview(view: &LauncherPreviewView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let content = match view {
        LauncherPreviewView::Video(video) => ctx.video_places.marker(*video).into_any_element(),
        LauncherPreviewView::Text(text) => caption(text.clone(), t)
            .text_color(t.color.on_video)
            .into_any_element(),
    };
    div()
        .relative()
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .bg(t.color.video)
        .child(content)
}

fn body(view: &LauncherBodyView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let centered = || div().size_full().flex().items_center().justify_center();
    match view {
        LauncherBodyView::Text(text) => centered()
            .child(note(text, t).whitespace_normal())
            .into_any_element(),
        LauncherBodyView::System(pick) => centered()
            .child(action("launcher-pick", pick, ButtonKind::Primary, ctx))
            .into_any_element(),
        LauncherBodyView::Sources { notice, tiles } => {
            sources::render(notice.as_ref(), tiles, ctx).into_any_element()
        }
        LauncherBodyView::Settings(settings) => self::settings(settings, ctx).into_any_element(),
    }
}

fn note(text: &str, t: &Theme) -> Div {
    div()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .child(SharedString::from(text.to_owned()))
}

/// Settings of the source chosen (F454).
fn settings(view: &LauncherSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let selects = view.selects.iter().map(|view| select(view, ctx));
    div()
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .child(
            div()
                .font_weight(t.weight.medium)
                .truncate()
                .child(SharedString::from(view.name.clone())),
        )
        .child(div().flex().gap(t.space.x2l).children(selects))
        .children(view.sound.as_ref().map(|view| sound(view, ctx)))
}

/// "Share the sound", or why it cannot be.
fn sound(view: &LauncherSoundView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = "launcher-sound";
    let row = div().flex().flex_col().gap(t.space.xs);
    match &view.missing {
        None => row.child(toggle(id, &view.label, view.on, view.intent.clone(), ctx)),
        Some(missing) => row
            .child(toggle_disabled(id, &view.label, view.on, t))
            .child(note(missing, t)),
    }
}

/// What went wrong and what to do about it, then the buttons.
fn footer(view: &LauncherView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let secondary = ButtonKind::Secondary;
    let close = Intent::Launcher(LauncherIntent::Close);
    let settings = view.camera_settings.as_ref();
    let back = view.back.as_ref();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.md)
        .child(
            div().flex_1().min_w_0().children(
                error_text(view.problem.as_ref(), t).map(|text| text.whitespace_normal()),
            ),
        )
        .children(settings.map(|open| action("launcher-access", open, secondary, ctx)))
        .child(button(
            "launcher-close",
            CommonLabel::Cancel.text(ctx.lang),
            secondary,
            Some(ctx.intents.on_click(close)),
            t,
        ))
        .children(back.map(|back| action("launcher-back", back, secondary, ctx)))
        .child(action(
            "launcher-forward",
            &view.forward,
            ButtonKind::Primary,
            ctx,
        ))
}

/// Button of the launcher, greyed without an intent.
fn action(id: &'static str, view: &LauncherButtonView, kind: ButtonKind, ctx: &Ctx) -> Div {
    let on_click = view.intent.clone();
    let on_click = on_click.map(|intent| ctx.intents.on_click(intent));
    let button = button(id, view.label.clone(), kind, on_click, ctx.theme);
    div().flex().flex_none().child(button)
}
