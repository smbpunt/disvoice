//! Image viewer (F242, F268): the image large in the window, at its size
//! or reduced to fit, centred; its name, "2 / 3", "Save as…" (the
//! system's save dialog) and a close button in a bar under the strip that
//! stands for the title bar (where a press moves the window and the
//! system's buttons sit: `viewer_insets`); arrows to the other images of
//! the message; Esc or a click beside it closes. No zoom. The whole image
//! comes through the picture cache, released on close.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use disvoice_client_core::app::{
    DesktopSystem, DownloadStage, DownloadView, FilesIntent, ImageViewerView, Intent,
    PictureIntent, ViewerStep, WholeView, fitted, viewer_insets,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ObjectFit, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, div, point, px, size,
};

use super::Ctx;
use super::attachments::{bar as progress_bar, cached, whole_key};
use super::controls::{chip, square_button};
use super::top_bar;
use crate::icons;
use crate::intents::Intents;

fn picture(intent: PictureIntent) -> Intent {
    Intent::Files(FilesIntent::Pictures(intent))
}

/// ← and →: the image before or after (F242); the root has the focus
/// while the viewer is open.
pub(crate) fn on_key(intents: Intents) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, _, cx| {
        let step = match event.keystroke.key.as_str() {
            "left" => ViewerStep::Previous,
            "right" => ViewerStep::Next,
            _ => return,
        };
        cx.stop_propagation();
        intents.send(picture(PictureIntent::Step(step)));
    }
}

/// The viewer over the whole window: its bar under the title strip, the
/// image centred in the window with as much room below as above.
pub(crate) fn render(viewer: &ImageViewerView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let close = picture(PictureIntent::Close);
    let intents = ctx.intents.clone();
    let insets = viewer_insets(
        DesktopSystem::current(),
        f32::from(top_bar::height(t)),
        f32::from(t.pictures.viewer_bar),
    );
    div()
        .id("image-viewer")
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .bg(t.color.overlay)
        // Nothing under the viewer gets the pointer: no wheel, no hover,
        // no click.
        .occlude()
        // A click beside the image closes; one on it or on a control does
        // not reach here.
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            intents.send(close.clone());
        })
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(insets.stage_inset))
                .bottom(px(insets.stage_inset))
                .flex()
                .items_center()
                .gap(t.space.md)
                .px(t.space.md)
                .child(arrow(viewer.previous.clone(), Side::Previous, viewer, ctx))
                .child(stage(viewer, ctx))
                .child(arrow(viewer.next.clone(), Side::Next, viewer, ctx)),
        )
        .child(
            bar(viewer, ctx)
                .absolute()
                .left_0()
                .right_0()
                .top(px(insets.bar_top)),
        )
        .into_any_element()
}

/// Name, position, "Save as…" and its progress, close button.
fn bar(viewer: &ImageViewerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .h(t.pictures.viewer_bar)
        .flex_none()
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .text_color(t.color.on_video)
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(t.weight.semibold)
                .child(SharedString::from(viewer.name.clone())),
        )
        .children(
            viewer
                .position
                .clone()
                .map(|position| div().flex_none().child(SharedString::from(position))),
        )
        .child(div().flex_1())
        .children(
            viewer
                .saving
                .as_ref()
                .map(|saving| saving_line(saving, ctx)),
        )
        .child(
            chip(
                "image-viewer-save",
                viewer.save_as.clone(),
                false,
                Some(save_as(viewer, ctx.intents.clone())),
                t,
            )
            .flex_none(),
        )
        .child(square_button(
            "image-viewer-close",
            icons::WINDOW_CLOSE,
            &viewer.close_label,
            Some(picture(PictureIntent::Close)),
            ctx,
        ))
}

/// Progress of "Save as", then "Downloaded: name".
fn saving_line(saving: &DownloadView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .w(t.pictures.card_width)
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .text_size(t.text.sm)
        .text_color(t.color.on_video)
        .child(SharedString::from(saving.detail.clone()))
        .when(saving.stage == DownloadStage::Running, |column| {
            column.child(progress_bar(saving.permille, t))
        })
}

/// "Save as…": the system's save dialog, in the download folder, the
/// received name made safe by the model suggested.
fn save_as(
    viewer: &ImageViewerView,
    intents: Intents,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let name = viewer.save_name.clone();
    let folder = viewer.save_folder.clone();
    let (server, channel, file) = (viewer.server, viewer.channel, viewer.file);
    move |_, _, cx| {
        cx.stop_propagation();
        let folder = folder.clone().unwrap_or_else(|| PathBuf::from("/"));
        let answer = cx.prompt_for_new_path(&folder, Some(&name));
        let intents = intents.clone();
        cx.spawn(async move |_| {
            // Sent even if the viewer closed or another thread opened
            // meanwhile: the model saves the picture of the thread the
            // dialog was opened for.
            if let Ok(Ok(Some(path))) = answer.await {
                let save = PictureIntent::SaveAs {
                    server,
                    channel,
                    file,
                    path,
                };
                intents.send(picture(save));
            }
        })
        .detach();
    }
}

#[derive(Clone, Copy)]
enum Side {
    Previous,
    Next,
}

/// Round arrow, or its empty place at an end (no wrap).
fn arrow(intent: Option<Intent>, side: Side, viewer: &ImageViewerView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let (id, icon, hint) = match side {
        Side::Previous => (
            "image-viewer-previous",
            icons::CHEVRON_LEFT,
            &viewer.previous_label,
        ),
        Side::Next => (
            "image-viewer-next",
            icons::CHEVRON_RIGHT,
            &viewer.next_label,
        ),
    };
    match intent {
        Some(intent) => square_button(id, icon, hint, Some(intent), ctx)
            .size(t.pictures.arrow)
            .rounded_full()
            // The click goes to the arrow only.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element(),
        None => div().size(t.pictures.arrow).flex_none().into_any_element(),
    }
}

/// The image, at its size or reduced to fit; "Loading…" or why not.
fn stage(viewer: &ImageViewerView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let content = match &viewer.picture {
        WholeView::Ready(_) => {
            let name = SharedString::from(viewer.name.clone());
            let stage = Rc::new(Cell::new(None));
            let drawn = Rc::clone(&stage);
            let (key, cache, announced) = (whole_key(viewer), ctx.pictures.clone(), viewer.size);
            div()
                .size_full()
                .on_children_prepainted(move |bounds, _, _| drawn.set(bounds.first().copied()))
                .id("image-viewer-picture")
                // A click on the image itself does not close; one beside
                // it, in its stage, does. Where the image lies is computed
                // from its decoded sides, not the announced ones.
                .on_click(move |event, _, cx| {
                    let sides = cache.read(cx).decoded_size(&key).unwrap_or(announced);
                    if on_picture(stage.get(), sides, event.position()) {
                        cx.stop_propagation();
                    }
                })
                .child(
                    cached(whole_key(viewer), ctx.pictures, ObjectFit::ScaleDown)
                        .with_fallback(move || name.clone().into_any_element()),
                )
                .into_any_element()
        }
        WholeView::Loading(text) | WholeView::Unavailable(text) => div()
            .text_color(t.color.on_video)
            .child(SharedString::from(text.clone()))
            .into_any_element(),
    };
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
        .into_any_element()
}

/// Is `at` on the picture drawn in `stage` (scaled down to fit, centred)?
fn on_picture(
    stage: Option<Bounds<Pixels>>,
    (width, height): (u64, u64),
    at: Point<Pixels>,
) -> bool {
    let Some(stage) = stage else {
        return false;
    };
    let room = (f32::from(stage.size.width), f32::from(stage.size.height));
    let ((left, top), (shown_width, shown_height)) = fitted(width, height, room);
    let picture = Bounds::new(
        stage.origin + point(px(left), px(top)),
        size(px(shown_width), px(shown_height)),
    );
    picture.contains(&at)
}
