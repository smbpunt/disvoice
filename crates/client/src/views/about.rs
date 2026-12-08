//! Onglet « À propos » des réglages (F147) : nom et version, commit et date
//! de construction, licence et dépôt, système, dossier des données ;
//! « Exporter les journaux » (F148) ; et, après un triple clic sur la
//! version, la vue des journaux sous la page (F149).

use std::path::PathBuf;

use disvoice_client_core::app::{AboutView, ExportStatus, ExportView, Intent, SettingsTab};
use disvoice_client_core::i18n::SettingsPageLabel;
use gpui::{
    App, ClickEvent, Div, InteractiveElement as _, ParentElement as _, PathPromptOptions,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::settings::section;
use super::widgets::{ButtonKind, button, error_text, link};
use super::{Ctx, logs};
use crate::intents::Intents;
use crate::theme::Theme;

/// Contenu de l'onglet, et les journaux dessous s'ils sont ouverts.
pub(crate) fn render(about: &AboutView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    section(SettingsTab::About.text(ctx.lang), ctx)
        .child(title(about, ctx))
        .child(text(format!("{} · {}", about.commit, about.built_at), t))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xl)
                .child(text(about.license.clone(), t))
                .child(link(
                    "about-repository",
                    about.repository.clone(),
                    open_url(about.repository.clone()),
                    t,
                )),
        )
        .child(text(about.system.clone(), t))
        .child(data_dir(about.data_dir.clone(), ctx))
        .child(export(&about.export, ctx))
        .children(about.logs.as_ref().map(|view| logs::render(view, ctx)))
}

/// « Disvoice » et la version ; un triple clic sur la version ouvre les
/// journaux, sans que rien ne l'indique (F149).
fn title(about: &AboutView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    div()
        .flex()
        .items_baseline()
        .gap(t.space.md)
        .text_size(t.text.lg)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(about.name.clone()))
        .child(
            div()
                .id("about-version")
                .font_weight(t.weight.regular)
                .text_color(t.color.muted)
                .child(SharedString::from(about.version.clone()))
                .on_click(move |event: &ClickEvent, _: &mut Window, _: &mut App| {
                    intents.send(Intent::ClickVersion(event.click_count()));
                }),
        )
}

fn text(value: String, t: &Theme) -> Div {
    div()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .child(SharedString::from(value))
}

/// Dossier des données du client et « Ouvrir le dossier ».
fn data_dir(path: PathBuf, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(
            text(path.display().to_string(), t)
                .min_w_0()
                .whitespace_normal(),
        )
        .child(button(
            "about-open-dir",
            SettingsPageLabel::OpenDataDir.text(ctx.lang),
            ButtonKind::Secondary,
            Some(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_with_system(&path)),
            t,
        ))
}

/// « Exporter les journaux », puis le chemin écrit ou l'erreur (F148).
fn export(view: &ExportView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let (enabled, outcome) = match &view.status {
        ExportStatus::Idle => (true, None),
        ExportStatus::Running => (false, None),
        ExportStatus::Written(path) => (
            true,
            Some(
                div()
                    .text_size(t.text.sm)
                    .whitespace_normal()
                    .text_color(t.color.online_text)
                    .child(SharedString::from(path.clone())),
            ),
        ),
        ExportStatus::Failed(error) => (true, error_text(Some(error), t)),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(div().child(button(
            "about-export",
            view.label.clone(),
            ButtonKind::Secondary,
            enabled.then(|| pick_folder(ctx.intents.clone())),
            t,
        )))
        .children(outcome)
}

/// Sélecteur de dossier du système, puis l'export vers le dossier choisi.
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
                && let Some(dir) = paths.into_iter().next()
            {
                intents.send(Intent::ExportLogs(dir));
            }
        })
        .detach();
    }
}

/// Ouvre `url` dans le navigateur.
fn open_url(url: String) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.open_url(&url)
}
