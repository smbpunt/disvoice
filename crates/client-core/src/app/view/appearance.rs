//! "Appearance" tab (F161, F186): "Theme" and "Language",
//! each with its choices, in the displayed language, "Fixed backdrop" (F498), "Ignore server themes" (F510), then the download
//! folder (F243), "Play GIFs automatically" (F273), "Hide profile
//! pictures" (F301), "Hide link previews" (F396), the agreement of the YouTube videos (F531), and the window settings
//! (F350, F355).

use super::super::intent::{FilesIntent, Intent, LinkPreviewIntent, SettingsTab};
use super::super::interface_prefs::{
    FixedBackdrop, GifAutoplay, LinkPreviews, ProfilePhotos, ServerThemes,
};
use super::super::model::AppModel;
use super::select::SelectView;
use super::themes::{ImportedThemeView, ThemeWorkView};
use crate::i18n::{
    LanguageChoice, LinkPreviewLabel, PictureLabel, SettingsLabel, ThemeLabel, TransferLabel,
};

/// A choice of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceOption {
    /// Label ("System", "Light"...).
    pub label: String,
    /// Choix actuel.
    pub selected: bool,
    /// Action sent on click.
    pub intent: Intent,
}

/// Onglet « Apparence ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceView {
    /// Tab title.
    pub title: String,
    /// The themes: "System", those of Disvoice, the imported ones (F494).
    pub theme: SelectView,
    /// Why the chosen theme does not apply, if it does not (F504).
    pub theme_problem: Option<String>,
    /// The imported themes, to remove them.
    pub imported: Vec<ImportedThemeView>,
    /// What an import or a removal asks or says (F500 to F504).
    pub theme_work: ThemeWorkView,
    /// "Fixed backdrop" (F498).
    pub fixed_backdrop: CheckboxView,
    /// "Ignore server themes" (F510), under it.
    pub ignore_server_themes: CheckboxView,
    /// « Langue ».
    pub language_title: String,
    /// "System", "Français", "English".
    pub languages: Vec<AppearanceOption>,
    /// Download folder (F243).
    pub downloads: DownloadFolderView,
    /// "Play GIFs automatically" (F273).
    pub gif_autoplay: CheckboxView,
    /// "Hide profile pictures" (F301).
    pub hide_photos: CheckboxView,
    /// "Hide link previews" (F396), under it.
    pub hide_previews: CheckboxView,
    /// The agreement of the YouTube videos (F531).
    pub watch: super::WatchSettingsView,
    /// The close button and the launch at session start (F350, F355).
    pub desktop: super::DesktopSettingsView,
}

/// A checkbox of the tab: "Play GIFs automatically" (F273), "Hide
/// profile pictures" (F301).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckboxView {
    /// Checkbox label.
    pub label: String,
    /// Ticked.
    pub on: bool,
    /// Click action.
    pub intent: Intent,
}

/// Download folder setting (F243).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadFolderView {
    /// "Download folder".
    pub title: String,
    /// Folder downloads go to, or "No folder".
    pub folder: String,
    /// "Choose…": opens a folder picker, then
    /// `FilesIntent::SetDownloadFolder(Some(..))`.
    pub choose: String,
    /// "Default", back to the system's Downloads folder, when another
    /// folder is chosen.
    pub reset: Option<String>,
}

pub(super) fn view(model: &AppModel) -> AppearanceView {
    let lang = model.lang();
    let chosen = &model.interface;
    let imported = super::themes::imported(model);
    AppearanceView {
        title: SettingsTab::Appearance.text(lang).to_owned(),
        theme: super::themes::menu(model, &imported),
        theme_problem: super::themes::not_applied(model, &imported),
        imported,
        theme_work: super::themes::work(model),
        fixed_backdrop: CheckboxView {
            label: ThemeLabel::FixedBackdrop.text(lang).to_owned(),
            on: chosen.fixed_backdrop == FixedBackdrop::On,
            intent: Intent::ToggleFixedBackdrop,
        },
        ignore_server_themes: CheckboxView {
            label: ThemeLabel::IgnoreServerThemes.text(lang).to_owned(),
            on: chosen.server_themes == ServerThemes::Ignored,
            intent: Intent::ToggleServerThemes,
        },
        language_title: SettingsLabel::LanguageTitle.text(lang).to_owned(),
        languages: LanguageChoice::ALL
            .into_iter()
            .map(|language| AppearanceOption {
                label: SettingsLabel::Language(language).text(lang).to_owned(),
                selected: chosen.language == language,
                intent: Intent::SetLanguage(language),
            })
            .collect(),
        downloads: download_folder(model),
        gif_autoplay: CheckboxView {
            label: PictureLabel::Autoplay.text(lang).to_owned(),
            on: chosen.gif_autoplay == GifAutoplay::On,
            intent: Intent::Files(FilesIntent::ToggleGifAutoplay),
        },
        hide_photos: CheckboxView {
            label: PictureLabel::HidePhotos.text(lang).to_owned(),
            on: chosen.profile_photos == ProfilePhotos::Hidden,
            intent: Intent::Files(FilesIntent::ToggleProfilePhotos),
        },
        hide_previews: CheckboxView {
            label: LinkPreviewLabel::Hide.text(lang).to_owned(),
            on: chosen.link_previews == LinkPreviews::Hidden,
            intent: Intent::LinkPreview(LinkPreviewIntent::ToggleHidden),
        },
        watch: super::watch::settings(model),
        desktop: super::desktop::settings(model),
    }
}

fn download_folder(model: &AppModel) -> DownloadFolderView {
    let lang = model.lang();
    let folder = match model.download_folder() {
        Some(folder) => folder.display().to_string(),
        None => TransferLabel::FolderNone.text(lang).to_owned(),
    };
    DownloadFolderView {
        title: TransferLabel::FolderTitle.text(lang).to_owned(),
        folder,
        choose: TransferLabel::FolderChoose.text(lang).to_owned(),
        reset: model
            .interface
            .download_dir
            .is_some()
            .then(|| TransferLabel::FolderDefault.text(lang).to_owned()),
    }
}
