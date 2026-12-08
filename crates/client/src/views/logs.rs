//! Vue « Journaux » (F64), sous « À propos » après un triple clic sur la
//! version (F149) : dernières lignes, la plus récente en tête, filtre par
//! niveau, « Copier » et « Ouvrir le fichier ».

use std::path::PathBuf;

use disvoice_client_core::app::{Intent, LogLevel, LogLevelFilter, LogLine, LogsView};
use disvoice_client_core::i18n::{Lang, SettingsPageLabel};
use gpui::{
    App, ClickEvent, ClipboardItem, Div, ParentElement as _, SharedString, Styled as _, Window,
    div, rgb,
};

use super::Ctx;
use super::controls::chip;
use super::settings::section;
use super::widgets::{ButtonKind, button, caption, error_text};
use crate::theme;

/// Vue des journaux.
pub(crate) fn render(logs: &LogsView, ctx: &Ctx) -> Div {
    section(SettingsPageLabel::LogsTitle.text(ctx.lang))
        .child(caption(SettingsPageLabel::LogsHint.text(ctx.lang)))
        .child(toolbar(logs, ctx))
        .children(error_text(logs.error.as_ref()))
        .child(lines(&logs.lines, ctx.lang))
}

/// Filtres de niveau à gauche, « Copier » et « Ouvrir le fichier » à droite.
fn toolbar(logs: &LogsView, ctx: &Ctx) -> Div {
    let filters = div()
        .flex()
        .flex_wrap()
        .gap_1()
        .children(LogLevelFilter::ALL.into_iter().map(|filter| {
            chip(
                SharedString::from(format!("log-filter-{filter:?}")),
                filter.text(ctx.lang),
                filter == logs.filter,
                Some(ctx.intents.on_click(Intent::FilterLogs(filter))),
            )
        }));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(filters)
        .child(
            div()
                .flex()
                .gap_2()
                .child(button(
                    "copy-logs",
                    SettingsPageLabel::CopyLogs.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(copy(logs.text())),
                ))
                .child(button(
                    "open-logs",
                    SettingsPageLabel::OpenLogFile.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(open_with_system(ctx.log_file.to_path_buf())),
                )),
        )
}

fn lines(lines: &[LogLine], lang: Lang) -> Div {
    let list = div()
        .flex()
        .flex_col()
        .gap(gpui::px(2.))
        .p_3()
        .rounded_md()
        .bg(rgb(theme::SERVERS_BG))
        .font_family("Menlo")
        .text_xs();
    if lines.is_empty() {
        return list.child(caption(SettingsPageLabel::NoLogLine.text(lang)));
    }
    list.children(lines.iter().map(|line| {
        div()
            .whitespace_normal()
            .text_color(rgb(color(line.level)))
            .child(SharedString::from(line.text.clone()))
    }))
}

/// Couleur d'une ligne selon son niveau.
fn color(level: Option<LogLevel>) -> u32 {
    match level {
        Some(LogLevel::Error) => theme::DANGER,
        Some(LogLevel::Warn) => theme::PENDING,
        Some(LogLevel::Info) => theme::TEXT,
        Some(LogLevel::Debug | LogLevel::Trace) | None => theme::MUTED,
    }
}

/// Copie `text` dans le presse-papiers.
fn copy(text: String) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
}

/// Ouvre `path` avec l'application par défaut du système.
fn open_with_system(path: PathBuf) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.open_with_system(&path)
}
