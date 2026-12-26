//! "Apparence" tab of the settings (F161, F186): the themes
//! ([`super::themes`]), "Langue" as a row of exclusive choices, then the download
//! folder with a folder picker (F243), then the "Animer les GIF
//! automatiquement" checkbox (F273), "Masquer les photos" (F301) and
//! "Masquer les aperçus de liens" (F396), the agreement of the YouTube videos
//! (F531), then the window settings (F350,
//! F355), greyed with a note where the system does not offer them. The
//! texts and choices come from the view.

use disvoice_client_core::app::{
    AppearanceOption, AppearanceView, DesktopSettingsView, DownloadFolderView, FilesIntent, Intent,
};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div,
};

use super::controls::{chip, setting, toggle};
use super::settings::section;
use super::widgets::section_label;
use super::{Ctx, themes, watch_notice};
use crate::intents::Intents;

/// Content of the tab.
pub(crate) fn render(view: &AppearanceView, ctx: &Ctx, cx: &App) -> Div {
    section(&view.title, ctx)
        .child(themes::render(view, ctx, cx))
        .child(choices(
            &view.language_title,
            "language",
            &view.languages,
            ctx,
        ))
        .child(download_folder(&view.downloads, ctx))
        .child(toggle(
            "gif-autoplay",
            &view.gif_autoplay.label,
            view.gif_autoplay.on,
            view.gif_autoplay.intent.clone(),
            ctx,
        ))
        .child(toggle(
            "hide-photos",
            &view.hide_photos.label,
            view.hide_photos.on,
            view.hide_photos.intent.clone(),
            ctx,
        ))
        .child(toggle(
            "hide-previews",
            &view.hide_previews.label,
            view.hide_previews.on,
            view.hide_previews.intent.clone(),
            ctx,
        ))
        .child(watch_notice::settings(&view.watch, ctx))
        .child(window_settings(&view.desktop, ctx))
}

/// The close button, then the launch at session start and "Start
/// minimized" under it (F350, F355).
fn window_settings(view: &DesktopSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(setting("close-to-tray", &view.close_to_tray, ctx))
        .child(setting("autostart", &view.autostart, ctx))
        .child(
            div()
                .pl(t.space.x2l)
                .child(setting("start-minimized", &view.start_minimized, ctx)),
        )
}

/// Download folder: where it is, "Choose…", "Default" (F243).
fn download_folder(view: &DownloadFolderView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let reset = view.reset.as_ref().map(|label| {
        let intent = Intent::Files(FilesIntent::SetDownloadFolder(None));
        chip(
            "download-folder-default",
            label.clone(),
            false,
            Some(ctx.intents.on_click(intent)),
            t,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(&view.title, t))
        .child(
            div()
                .text_size(t.text.sm)
                .text_color(t.color.secondary)
                .child(SharedString::from(view.folder.clone())),
        )
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .child(chip(
                    "download-folder-choose",
                    view.choose.clone(),
                    false,
                    Some(pick_folder(ctx.intents.clone())),
                    t,
                ))
                .children(reset),
        )
}

/// Native picker of an existing folder.
fn pick_folder(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(folder) = paths.into_iter().next()
            {
                intents.send(Intent::Files(FilesIntent::SetDownloadFolder(Some(folder))));
            }
        })
        .detach();
    }
}

/// Row of exclusive choices, under a title.
fn choices(title: &str, id: &str, options: &[AppearanceOption], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(title, t))
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .children(options.iter().enumerate().map(|(index, option)| {
                    chip(
                        SharedString::from(format!("{id}-{index}")),
                        option.label.clone(),
                        option.selected,
                        Some(ctx.intents.on_click(option.intent.clone())),
                        t,
                    )
                })),
        )
}
