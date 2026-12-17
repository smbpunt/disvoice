//! Card of a file of a message (F243, F269): name and size, then
//! "Download", its progress and "Cancel", or "Downloaded: name" with the
//! arrow that shows the written file in the system's file browser. The
//! client never opens the file.

use disvoice_client_core::app::{DownloadStage, FileId, FilesIntent, Intent, MessageFileView};
use disvoice_client_core::i18n::TransferLabel;
use gpui::{
    Div, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div, px, relative,
};

use super::super::controls::{chip, tool_button};
use super::super::message::Painter;
use crate::icons;
use crate::theme::Theme;

/// Height of a download's progress bar.
const BAR_HEIGHT: f32 = 4.0;

/// Card of a file (F243): name and size, then "Download", its progress
/// and "Cancel", or "Downloaded: name".
pub(super) fn card(file: &MessageFileView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let stage = file.download.as_ref().map(|download| download.stage);
    let detail = match &file.download {
        Some(download) => match download.stage {
            DownloadStage::Running | DownloadStage::Done => download.detail.clone(),
            DownloadStage::Failed => file.size.clone(),
        },
        None => file.size.clone(),
    };
    let bar = file
        .download
        .as_ref()
        .filter(|download| download.stage == DownloadStage::Running)
        .map(|download| bar(download.permille, t));
    div()
        .w(t.pictures.card_width)
        .max_w_full()
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(t.color.divider)
        .bg(t.color.card)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(t.space.hair)
                .text_size(t.text.sm)
                .child(line(&file.name, t.color.text))
                .child(line(&detail, t.color.muted))
                .children(bar),
        )
        .children(card_action(file.file, stage, ctx))
        .children(
            file.reveal
                .as_ref()
                .map(|hint| reveal(file.file, hint, ctx)),
        )
}

/// Small arrow of a downloaded file (F269): shows it selected in the
/// system's file browser, otherwise its folder; "Show in folder" in its
/// tooltip.
fn reveal(file: FileId, hint: &str, ctx: &Painter<'_>) -> impl IntoElement {
    let id = SharedString::from(format!("reveal-{}", file.get()));
    let intent = Intent::Files(FilesIntent::Reveal(file));
    tool_button(id, icons::REVEAL, hint, ctx.theme).on_click(ctx.intents.on_click_here(intent))
}

fn line(text: &str, color: gpui::Hsla) -> Div {
    div()
        .truncate()
        .text_color(color)
        .child(SharedString::from(text.to_owned()))
}

/// "Cancel" while it comes, nothing once written, otherwise "Download".
fn card_action(
    file: FileId,
    stage: Option<DownloadStage>,
    ctx: &Painter<'_>,
) -> Option<gpui::Stateful<Div>> {
    let id = file.get();
    let (name, label, intent) = match stage {
        Some(DownloadStage::Running) => (
            format!("cancel-download-{id}"),
            TransferLabel::Cancel,
            FilesIntent::CancelDownload(file),
        ),
        Some(DownloadStage::Done) => return None,
        Some(DownloadStage::Failed) | None => (
            format!("download-{id}"),
            TransferLabel::Download,
            FilesIntent::Download(file),
        ),
    };
    let click = ctx.intents.on_click_here(Intent::Files(intent));
    Some(chip(
        SharedString::from(name),
        label.text(ctx.lang),
        false,
        Some(click),
        ctx.theme,
    ))
}

/// Progress bar of a download, `permille` filled.
pub(crate) fn bar(permille: u16, t: &Theme) -> Div {
    div()
        .h(px(BAR_HEIGHT))
        .w_full()
        .rounded(t.radius.sm)
        .bg(t.color.field)
        .child(
            div()
                .h_full()
                .w(relative(f32::from(permille) / 1000.0))
                .rounded(t.radius.sm)
                .bg(t.color.solid),
        )
}
