//! Imported themes with the real engine and a real folder (F500 to F504).

use std::path::Path;
use std::sync::Arc;

use disvoice_theme::BuiltIn;

use super::super::AppHandle;
use super::WAIT;
use super::interface::launch;
use crate::app::intent::{Intent, SettingsTab, ThemeIntent};
use crate::app::interface_prefs::{InterfacePrefs, ThemeChoice};
use crate::app::themes::disk;
use crate::app::themes::import::ImportRefusal;
use crate::app::themes::library::{ImportedId, ThemeFault};
use crate::app::themes::samples::{plain_png, theme, write};
use crate::app::view::{AppView, AppearanceView, ModalView, SettingsView, ThemeWorkView};

fn tab(view: &AppView) -> Option<&AppearanceView> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match settings.as_ref() {
            SettingsView::Appearance(tab) => Some(tab),
            _ => None,
        },
        _ => None,
    }
}

async fn wait(app: &AppHandle, what: &str, holds: impl Fn(&AppView) -> bool) -> Arc<AppView> {
    let mut views = app.views();
    let seen = tokio::time::timeout(WAIT, views.wait_for(|view| holds(view))).await;
    let seen = seen.unwrap_or_else(|_| panic!("{what}"));
    Arc::clone(&seen.expect("engine running"))
}

/// Launches the client on this folder, on the "Appearance" tab.
async fn opened(dir: &Path) -> AppHandle {
    let app = launch(dir, "fr-FR").await;
    app.send(Intent::OpenSettings);
    app.send(Intent::ShowSettingsTab(SettingsTab::Appearance));
    wait(&app, "tab open", |view| tab(view).is_some()).await;
    app
}

/// Imports the file and waits for what the tab then says.
async fn import(app: &AppHandle, file: &Path) -> Arc<AppView> {
    app.send(Intent::Theme(ThemeIntent::Dismiss));
    wait(app, "tab at rest", |view| {
        tab(view).is_some_and(|tab| tab.theme_work == ThemeWorkView::Idle)
    })
    .await;
    app.send(Intent::Theme(ThemeIntent::Import(file.to_path_buf())));
    wait(app, "import ended", |view| {
        tab(view).is_some_and(|tab| {
            !matches!(
                tab.theme_work,
                ThemeWorkView::Idle | ThemeWorkView::Importing
            )
        })
    })
    .await
}

fn chosen(dir: &Path) -> Option<ImportedId> {
    match InterfacePrefs::load(dir).unwrap().theme {
        ThemeChoice::Imported(id) => Some(id),
        _ => None,
    }
}

/// F499 to F503: a theme and its image are imported, applied, and still there
/// at the next launch, from the first view, once the files they came from are
/// gone; replaced after a question, then removed.
#[tokio::test]
async fn a_theme_is_imported_kept_replaced_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let app = opened(dir.path()).await;
    let view = import(&app, &write(source.path(), "Nuit", Some("fond.png"))).await;
    assert_eq!(view.theme.name.as_str(), "Nuit");
    let picture = view.backdrop.picture.clone().expect("its image");
    let sides = picture.decode().unwrap().buffer().dimensions();
    assert_eq!(sides, (64, 36));
    app.shutdown().await;
    drop(source);

    let app = opened(dir.path()).await;
    let first = app.views().borrow().clone();
    assert_eq!(first.theme, view.theme);
    let again = first.backdrop.picture.clone().expect("its image");
    assert!(again.same_file(&picture));

    let source = tempfile::tempdir().unwrap();
    let file = write(source.path(), "Nuit", None);
    let asked = import(&app, &file).await;
    assert!(matches!(
        tab(&asked).unwrap().theme_work,
        ThemeWorkView::AskReplace { .. }
    ));
    assert_eq!(asked.backdrop, first.backdrop, "nothing yet");
    app.send(Intent::Theme(ThemeIntent::ConfirmReplace));
    wait(&app, "replaced", |view| view.backdrop.picture.is_none()).await;

    let id = chosen(dir.path()).expect("choice saved");
    app.send(Intent::Theme(ThemeIntent::Remove(id)));
    app.send(Intent::Theme(ThemeIntent::ConfirmRemove));
    let view = wait(&app, "removed", |view| {
        tab(view).is_some_and(|tab| tab.imported.is_empty())
    })
    .await;
    assert_eq!(*view.theme, BuiltIn::Dark.theme().unwrap());
    app.shutdown().await;
    assert_eq!(chosen(dir.path()), None);
    assert!(!disk::path(dir.path(), id).exists());
}

/// F502: going from a theme to another shows its colors and its image at once:
/// no view has the ones without the other.
#[tokio::test]
async fn the_image_comes_with_the_colors() {
    let dir = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let app = opened(dir.path()).await;
    import(&app, &write(source.path(), "Nuit", Some("a.png"))).await;
    let id = chosen(dir.path()).expect("choice saved");
    app.send(Intent::SetTheme(ThemeChoice::Neon));
    let view = wait(&app, "Neon", |view| view.theme.name.as_str() != "Nuit").await;
    assert_eq!(view.backdrop.picture, None);
    app.send(Intent::SetTheme(ThemeChoice::Imported(id)));
    let view = wait(&app, "Nuit", |view| view.theme.name.as_str() == "Nuit").await;
    assert!(view.backdrop.picture.is_some());
    app.shutdown().await;
}

/// F500, F503: refused by its content or by the disk, an import leaves the
/// folder and the applied theme as they were.
#[tokio::test]
async fn a_refused_import_leaves_the_folder_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let app = opened(dir.path()).await;
    let bad = source.path().join("bad.toml");
    std::fs::write(&bad, theme("Nuit", Some("absent.png"))).unwrap();
    let view = import(&app, &bad).await;
    assert!(matches!(
        tab(&view).unwrap().theme_work,
        ThemeWorkView::Refused(ImportRefusal::Invalid(_))
    ));
    let folder = dir.path().join(disk::FOLDER);
    assert!(!folder.exists());

    std::fs::write(&folder, "in the way").unwrap();
    let view = import(&app, &write(source.path(), "Nuit", None)).await;
    let shown = tab(&view).unwrap();
    assert!(matches!(
        shown.theme_work,
        ThemeWorkView::Refused(ImportRefusal::NotKept(_))
    ));
    assert!(shown.imported.is_empty());
    assert_eq!(*view.theme, BuiltIn::Dark.theme().unwrap());
    app.shutdown().await;
    assert_eq!(chosen(dir.path()), None);
    assert_eq!(std::fs::read(&folder).unwrap(), b"in the way");
}

/// F504: the file of the chosen theme damaged, the client starts with that of
/// the system, lists the theme with its reason, and keeps the choice; the same
/// theme imported again applies.
#[tokio::test]
async fn a_damaged_theme_does_not_prevent_the_launch() {
    let dir = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let app = opened(dir.path()).await;
    let file = write(source.path(), "Nuit", Some("fond.png"));
    import(&app, &file).await;
    app.shutdown().await;
    let id = chosen(dir.path()).expect("choice saved");
    std::fs::write(disk::path(dir.path(), id), plain_png(4, 4, [0; 3])).unwrap();

    let app = opened(dir.path()).await;
    let view = app.views().borrow().clone();
    assert_eq!(*view.theme, BuiltIn::Dark.theme().unwrap());
    let [listed] = tab(&view).unwrap().imported.as_slice() else {
        panic!("one theme expected");
    };
    assert_eq!(listed.choose, Err(ThemeFault::Damaged));
    assert!(listed.selected);
    app.send(Intent::ToggleFixedBackdrop);
    let asked = import(&app, &file).await;
    assert_eq!(chosen(dir.path()), Some(id), "the choice is kept");
    assert!(matches!(
        tab(&asked).unwrap().theme_work,
        ThemeWorkView::AskReplace { .. }
    ));
    app.send(Intent::Theme(ThemeIntent::ConfirmReplace));
    let view = wait(&app, "applied", |view| view.theme.name.as_str() == "Nuit").await;
    assert!(view.backdrop.picture.is_some());
    app.shutdown().await;
}
