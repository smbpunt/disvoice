//! GIF library projected on screen (F250 to F252): the "GIF" tab of the
//! picker, its list, and the "GIF" tab of the admin menu.

use disvoice_protocol::{GifItem, GifLibraryState};

use super::super::arming::ArmTarget;
use super::super::inline_edit::EditTarget;
use super::super::intent::{AdminTab, GifIntent, Intent};
use super::super::model::AppModel;
use super::super::model::gifs::pictures::{ThumbState, plays};
use super::super::model::gifs::{Browse, Fetch, ImportStage, Lookup, Owner, tab_allowed};
use super::super::panels::admin::AdminPanel;
use super::super::reactions::{Picker, PickerTarget};
use super::gif_types::{
    AdminGifsView, GifCellView, GifChangesView, GifListBody, GifListFooter, GifListView,
    GifPickerView, GifSearchView, GifTabView,
};
use super::{ActionView, ThumbnailView, field_view};
use crate::files::display::thumbnail_box;
use crate::i18n::{GestureLabel, GifLabel, GifText, Lang, SearchLabel};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// "GIF" tab button of a picker opened on the draft, where the library is
/// enabled and the channel lets me send files (F236, F252).
pub(super) fn gif_tab(state: &ServerState, picker: &Picker, lang: Lang) -> Option<GifTabView> {
    let allowed = picker.target == PickerTarget::Draft && tab_allowed(state, picker.place.1);
    allowed.then(|| GifTabView {
        label: GifLabel::Tab.text(lang).to_owned(),
        selected: picker.gifs(),
        intent: Intent::Gifs(GifIntent::ShowTab),
    })
}

/// The "GIF" tab of the picker, when it is shown.
/// Without a list (server offline), it waits.
pub(super) fn picker_gifs(model: &AppModel) -> GifPickerView {
    let gifs = &model.files.gifs;
    let lang = model.lang();
    let list = match gifs.browse.as_ref().filter(|b| b.owner == Owner::Picker) {
        Some(browse) => list(model, browse, lang),
        None => GifListView {
            key: 0,
            body: GifListBody::Empty(GifLabel::Loading.text(lang).to_owned()),
            footer: GifListFooter::Nothing,
        },
    };
    GifPickerView {
        list,
        error: gifs.error.as_ref().map(|error| error.text(lang).to_owned()),
    }
}

/// The list of the shown GIFs.
fn list(model: &AppModel, browse: &Browse, lang: Lang) -> GifListView {
    let body = if browse.items.is_empty() {
        GifListBody::Empty(empty_text(browse, lang))
    } else {
        GifListBody::Cells(
            browse
                .items
                .iter()
                .map(|item| cell(model, browse, item, lang))
                .collect(),
        )
    };
    let footer = match &browse.fetch {
        Fetch::Waiting if !browse.items.is_empty() => {
            GifListFooter::Loading(GifLabel::Loading.text(lang).to_owned())
        }
        Fetch::Waiting => GifListFooter::Nothing,
        Fetch::Settled => match &browse.next {
            Some(_) => GifListFooter::More(ActionView {
                label: GifLabel::More.text(lang).to_owned(),
                intent: Intent::Gifs(GifIntent::More),
            }),
            None => GifListFooter::Nothing,
        },
        Fetch::Failed(error) => GifListFooter::Failed {
            text: GifText::LoadFailed(super::super::model::transfers::sending::request_why(error))
                .text(lang),
            retry: ActionView {
                label: GifLabel::Retry.text(lang).to_owned(),
                intent: Intent::Gifs(GifIntent::Retry),
            },
        },
    };
    GifListView {
        key: browse.list,
        body,
        footer,
    }
}

/// Why the list has no GIF.
fn empty_text(browse: &Browse, lang: Lang) -> String {
    match (&browse.lookup, &browse.fetch) {
        (Lookup::TooShort, _) => SearchLabel::TooShort.text(lang).to_owned(),
        (_, Fetch::Waiting) => GifLabel::Loading.text(lang).to_owned(),
        (_, Fetch::Failed(_)) => String::new(),
        (Lookup::MostSent, Fetch::Settled) => GifLabel::Empty.text(lang).to_owned(),
        (Lookup::Search(_), Fetch::Settled) => {
            let none = match browse.owner {
                Owner::Picker => GifLabel::NoResult,
                Owner::Admin => GifLabel::NoMatch,
            };
            none.text(lang).to_owned()
        }
    }
}

fn cell(model: &AppModel, browse: &Browse, item: &GifItem, lang: Lang) -> GifCellView {
    let pictures = &model.files.gifs.pictures;
    let (width, height) = thumbnail_box(item.width.get(), item.height.get());
    let thumbnail = match pictures.thumbnail(browse.server, &item.id) {
        ThumbState::Ready(bytes) => ThumbnailView::Ready(bytes.clone()),
        ThumbState::Failed => ThumbnailView::Missing(GifLabel::Unavailable.text(lang).into()),
        ThumbState::Waiting => ThumbnailView::Waiting,
    };
    GifCellView {
        server: browse.server,
        gif: item.id.clone(),
        name: item.name.to_string(),
        width,
        height,
        thumbnail,
        plays: browse.owner == Owner::Picker && plays(item),
        animation: pictures.playing(&item.id).cloned(),
        changes: (browse.owner == Owner::Admin).then(|| changes(model, browse, item, lang)),
    }
}

/// The name of a GIF with its pencil, and its trash.
fn changes(model: &AppModel, browse: &Browse, item: &GifItem, lang: Lang) -> GifChangesView {
    let (server, gif) = (browse.server, item.id.clone());
    let rename = GifLabel::Rename.text(lang).to_owned();
    let target = EditTarget::Gif(server, gif.clone());
    let question = GestureLabel::DeleteQuestion.text(lang);
    let texts = ("", question, GifLabel::RemoveHint.text(lang));
    GifChangesView {
        name: model.name_view(item.name.to_string(), target, Some(rename)),
        remove: model.confirm_view(ArmTarget::Gif(server, gif), texts),
    }
}

/// The search over the grid.
fn search(panel: &AdminPanel, lang: Lang) -> GifSearchView {
    let text = &panel.gifs.search;
    GifSearchView {
        field: field_view(text),
        clear: (!text.text().is_empty()).then(|| ActionView {
            label: GifLabel::ClearSearch.text(lang).to_owned(),
            intent: Intent::Gifs(GifIntent::ClearSearch),
        }),
    }
}

/// The "GIF" tab of the admin menu.
pub(super) fn admin_gifs(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
    lang: Lang,
) -> Option<AdminGifsView> {
    if panel.tab != AdminTab::Gifs {
        return None;
    }
    let enabled = state.gif_library() == GifLibraryState::Enabled;
    let (state_label, toggle, next) = if enabled {
        (
            GifLabel::Enabled,
            GifLabel::Disable,
            GifLibraryState::Disabled,
        )
    } else {
        (
            GifLabel::Disabled,
            GifLabel::Enable,
            GifLibraryState::Enabled,
        )
    };
    let gifs = &model.files.gifs;
    let browse = gifs.browse.as_ref().filter(|b| b.owner == Owner::Admin);
    let (imports, clear_imports) = imports(model, panel, lang);
    Some(AdminGifsView {
        state: state_label.text(lang).to_owned(),
        toggle: state.may(ServerRight::Administer).then(|| ActionView {
            label: toggle.text(lang).to_owned(),
            intent: Intent::Gifs(GifIntent::SetLibrary(next)),
        }),
        hint: (!enabled).then(|| GifLabel::DisabledHint.text(lang).to_owned()),
        import: enabled.then(|| GifLabel::Import.text(lang).to_owned()),
        list: browse.map(|browse| list(model, browse, lang)),
        search: enabled.then(|| search(panel, lang)),
        imports,
        clear_imports,
        error: gifs.error.as_ref().map(|error| error.text(lang).to_owned()),
    })
}

/// Where each imported file stands, and the cross once one is finished.
fn imports(model: &AppModel, panel: &AdminPanel, lang: Lang) -> (Vec<String>, Option<ActionView>) {
    let imports = &model.files.gifs.imports;
    let lines = imports
        .files(panel.server)
        .map(|file| import_line(&file.name, &file.stage, lang))
        .collect();
    let finished = imports
        .files(panel.server)
        .any(|file| file.stage.finished());
    let clear = finished.then(|| ActionView {
        label: GifLabel::ClearImports.text(lang).to_owned(),
        intent: Intent::Gifs(GifIntent::ClearImports),
    });
    (lines, clear)
}

/// Where an imported file stands, in words.
fn import_line(name: &str, stage: &ImportStage, lang: Lang) -> String {
    let text = match stage {
        ImportStage::Preparing | ImportStage::Uploading(_) | ImportStage::Importing(_) => {
            GifText::Importing(name.to_owned())
        }
        ImportStage::Done => GifText::Imported(name.to_owned()),
        ImportStage::Failed(why) => GifText::ImportFailed {
            name: name.to_owned(),
            why: why.clone(),
        },
        ImportStage::Unprepared(why) => GifText::Unprepared {
            name: name.to_owned(),
            why: *why,
        },
    };
    text.text(lang)
}
