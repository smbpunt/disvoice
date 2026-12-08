//! Vue « Journaux » (F64), sous « À propos » après un triple clic sur la
//! version (F149) : dernières lignes, la plus récente en tête, filtre par
//! niveau, « Copier » et « Ouvrir le fichier ».

use std::path::PathBuf;

use disvoice_client_core::app::{Intent, LogLevel, LogLevelFilter, LogLine, LogsView};
use disvoice_client_core::i18n::SettingsPageLabel;
use gpui::{
    App, ClickEvent, ClipboardItem, Div, Hsla, ParentElement as _, SharedString, Styled as _,
    Window, div,
};

use super::Ctx;
use super::controls::chip;
use super::settings::section;
use super::widgets::{ButtonKind, button, caption, error_text};
use crate::theme::Theme;

/// Vue des journaux.
pub(crate) fn render(logs: &LogsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    section(SettingsPageLabel::LogsTitle.text(ctx.lang), ctx)
        .child(caption(SettingsPageLabel::LogsHint.text(ctx.lang), t))
        .child(toolbar(logs, ctx))
        .children(error_text(logs.error.as_ref(), t))
        .child(lines(&logs.lines, ctx))
}

/// Filtres de niveau à gauche, « Copier » et « Ouvrir le fichier » à droite.
fn toolbar(logs: &LogsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let filters =
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.xs)
            .children(LogLevelFilter::ALL.into_iter().map(|filter| {
                chip(
                    SharedString::from(format!("log-filter-{filter:?}")),
                    filter.text(ctx.lang),
                    filter == logs.filter,
                    Some(ctx.intents.on_click(Intent::FilterLogs(filter))),
                    t,
                )
            }));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(filters)
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .child(button(
                    "copy-logs",
                    SettingsPageLabel::CopyLogs.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(copy(logs.text())),
                    t,
                ))
                .child(button(
                    "open-logs",
                    SettingsPageLabel::OpenLogFile.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(open_with_system(ctx.log_file.to_path_buf())),
                    t,
                )),
        )
}

fn lines(lines: &[LogLine], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let list = div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .p(t.space.xl)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.field)
        .font_family(t.font.mono)
        .text_size(t.text.xs);
    if lines.is_empty() {
        return list.child(caption(SettingsPageLabel::NoLogLine.text(ctx.lang), t));
    }
    list.children(lines.iter().map(|line| {
        div()
            .whitespace_normal()
            .text_color(color(line.level, t))
            .child(SharedString::from(line.text.clone()))
    }))
}

/// Couleur d'une ligne selon son niveau.
fn color(level: Option<LogLevel>, t: &Theme) -> Hsla {
    match level {
        Some(LogLevel::Error) => t.color.danger_text,
        Some(LogLevel::Warn) => t.color.pending_ink,
        Some(LogLevel::Info) => t.color.text,
        Some(LogLevel::Debug | LogLevel::Trace) | None => t.color.muted,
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
