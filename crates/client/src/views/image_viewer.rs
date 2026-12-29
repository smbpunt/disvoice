//! Image viewer (F242, F268): the image large in the window, at its size
//! or reduced to fit, centred; its name, "2 / 3", "Save as…" (the
//! system's save dialog) and a close button in a bar under the strip that
//! stands for the title bar (where a press moves the window and the
//! system's buttons sit: `viewer_insets`); arrows to the other images of
//! the message; Esc or a click beside it closes. No zoom. The image of a
//! direct link (F386) shows alone, its domain for a name, without "Save
//! as…" nor any other action of an attached file. The whole image
//! comes through the picture cache, released on close. Its rectangle is
//! computed in points from the window's size (`picture_frame`), not left
//! to the layout engine (B3).

use std::path::PathBuf;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    DesktopSystem, DownloadStage, DownloadView, FilesIntent, ImageViewerView, Intent, PictureFrame,
    PictureIntent, ViewerFileView, ViewerInsets, ViewerStep, WholeView, viewer_insets,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ObjectFit, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Window, div, px,
};

use super::Ctx;
use super::attachments::{bar as progress_bar, cached, whole_key};
use super::controls::{chip, square_button};
use super::top_bar;
use crate::icons;
use crate::intents::Intents;
use crate::tooltip::TipSide;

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
pub(crate) fn render(viewer: &ImageViewerView, ctx: &Ctx, window: &Window, cx: &App) -> AnyElement {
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
        .children(shown_picture(viewer, insets, ctx, window, cx))
        .child(
            bar(viewer, ctx)
                .absolute()
                .left_0()
                .right_0()
                .top(px(insets.bar_top)),
        )
        .into_any_element()
}

/// Name, position, "Save as…" and its progress (an attached image only),
/// close button.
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
                .file
                .as_ref()
                .and_then(|file| file.saving.as_ref())
                .map(|saving| saving_line(saving, ctx)),
        )
        .children(viewer.file.as_ref().map(|file| {
            chip(
                "image-viewer-save",
                file.save_as.clone(),
                false,
                Some(save_as(viewer.server, file, ctx.intents.clone())),
                t,
            )
            .flex_none()
        }))
        .child(square_button(
            "image-viewer-close",
            icons::WINDOW_CLOSE,
            (&viewer.close_label, TipSide::Below),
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
    server: ServerId,
    file: &ViewerFileView,
    intents: Intents,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let name = file.save_name.clone();
    let folder = file.save_folder.clone();
    let (channel, file) = (file.channel, file.file);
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
        Some(intent) => square_button(id, icon, (hint, TipSide::Below), Some(intent), ctx)
            .size(t.pictures.arrow)
            .rounded_full()
            // The click goes to the arrow only.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element(),
        None => div().size(t.pictures.arrow).flex_none().into_any_element(),
    }
}

/// Room between the arrows: "Loading…" or why not; the picture itself
/// is laid over it by [`shown_picture`].
fn stage(viewer: &ImageViewerView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let text = match &viewer.picture {
        WholeView::Ready(_) => None,
        WholeView::Loading(text) | WholeView::Unavailable(text) => Some(
            div()
                .text_color(t.color.on_video)
                .child(SharedString::from(text.clone())),
        ),
    };
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .children(text)
        .into_any_element()
}

/// The image, at its size or reduced to fit, centred, in the rectangle
/// `picture_frame` gives for this window: its decoded sides once known,
/// the announced ones before. A click on it does not close; one beside
/// it reaches the viewer, which does.
fn shown_picture(
    viewer: &ImageViewerView,
    insets: ViewerInsets,
    ctx: &Ctx,
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    let WholeView::Ready(_) = &viewer.picture else {
        return None;
    };
    let t = ctx.theme;
    let key = whole_key(viewer);
    let sides = ctx
        .pictures
        .read(cx)
        .decoded_size(&key)
        .unwrap_or(viewer.size);
    let room = window.viewport_size();
    // Each side keeps what the arrows' row of `render` puts there: its
    // margin `px(md)`, an arrow (or its empty place) and the `gap(md)`.
    let side = f32::from(t.space.md) * 2. + f32::from(t.pictures.arrow);
    let PictureFrame {
        left,
        top,
        width,
        height,
    } = insets.picture_frame((room.width.into(), room.height.into()), side, sides);
    let name = SharedString::from(viewer.name.clone());
    let picture = cached(key, ctx.pictures, ObjectFit::ScaleDown)
        .w(px(width))
        .h(px(height))
        .with_fallback(move || name.clone().into_any_element());
    Some(
        div()
            .id("image-viewer-picture")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(picture)
            .into_any_element(),
    )
}
