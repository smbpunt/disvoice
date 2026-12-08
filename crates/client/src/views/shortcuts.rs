//! Onglet « Raccourcis » des réglages (F142 à F145) : une ligne par action,
//! avec son raccourci, « Modifier » (appuyez sur une touche) et
//! « Effacer » ; sous la ligne en saisie, la consigne ou le refus ; en bas,
//! le refus d'écoute du système (F103).

use disvoice_client_core::app::{Intent, SettingsTab, ShortcutRowView, ShortcutsView};
use disvoice_client_core::i18n::SettingsPageLabel;
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::settings::{section, system_settings};
use super::widgets::{ButtonKind, button, caption, error_text};

/// Contenu de l'onglet.
pub(crate) fn render(view: &ShortcutsView, ctx: &Ctx) -> Div {
    section(SettingsTab::Shortcuts.text(ctx.lang), ctx)
        .children(
            view.rows
                .iter()
                .enumerate()
                .map(|(index, row)| line(index, row, ctx)),
        )
        .children(error_text(view.notice.as_ref(), ctx.theme).map(|text| text.whitespace_normal()))
        .children(system_settings(
            "shortcuts-system-settings",
            view.system_settings,
            ctx,
        ))
}

/// Une ligne : nom, raccourci, « Modifier », « Effacer », puis la consigne
/// ou le refus pendant sa saisie.
fn line(index: usize, row: &ShortcutRowView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hint = match (&row.error, &row.hint) {
        (Some(error), _) => error_text(Some(error), t),
        (None, Some(hint)) => Some(caption(hint.clone(), t)),
        (None, None) => None,
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xl)
                .child(
                    div()
                        .w(t.size.shortcut_label)
                        .text_color(t.color.body)
                        .child(row.line.text(ctx.lang)),
                )
                .child(
                    div()
                        .flex_1()
                        .font_family(t.font.mono)
                        .text_size(t.text.sm)
                        .text_color(t.color.text)
                        .child(SharedString::from(row.shortcut.clone())),
                )
                .child(button(
                    SharedString::from(format!("shortcut-edit-{index}")),
                    row.button.clone(),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::EditShortcut(row.line))),
                    t,
                ))
                .child(button(
                    SharedString::from(format!("shortcut-clear-{index}")),
                    SettingsPageLabel::ClearShortcut.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::ClearShortcut(row.line))),
                    t,
                )),
        )
        .children(hint)
}
