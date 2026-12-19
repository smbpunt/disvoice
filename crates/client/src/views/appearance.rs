//! "Apparence" tab of the settings (F161, F186): "Thème" and "Langue",
//! each as a row of exclusive choices, then the "Me prévenir
//! quand on répond à mes messages" checkbox (F216), then the download
//! folder with a folder picker (F243), then the "Animer les GIF
//! automatiquement" checkbox (F273), then the window settings (F350,
//! F355), greyed with a note where the system does not offer them. The
//! texts and choices come from the view; the chosen theme applies to all
//! windows as soon as clicked (T47).

use disvoice_client_core::app::{
    AppearanceOption, AppearanceView, DesktopSettingsView, DownloadFolderView, FilesIntent, Intent,
    SettingToggleView,
};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div,
};

use super::Ctx;
use super::controls::{chip, toggle, toggle_disabled};
use super::settings::section;
use super::widgets::section_label;
use crate::intents::Intents;

/// Content of the tab.
pub(crate) fn render(view: &AppearanceView, ctx: &Ctx) -> Div {
    section(&view.title, ctx)
        .child(choices(&view.theme_title, "theme", &view.themes, ctx))
        .child(choices(
            &view.language_title,
            "language",
            &view.languages,
            ctx,
        ))
        .child(toggle(
            "reply-notice",
            &view.reply_notice.label,
            view.reply_notice.on,
            view.reply_notice.intent.clone(),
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

/// A setting the system may not allow: greyed, its note under it.
fn setting(id: &'static str, view: &SettingToggleView, ctx: &Ctx) -> Div {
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
