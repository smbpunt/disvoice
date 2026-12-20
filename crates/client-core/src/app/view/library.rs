//! "Your servers" tab (F173 to F178): sections and cards, as
//! the arrangement ([`Library::arrange`]) sorted them.

use super::super::home::{self, Activity, Reach};
use super::super::library::{Entry, Folder, FolderId, Library, SortMode};
use super::super::model::photos::PhotoKey;
use super::super::model::{AppModel, Slot};
use super::super::monogram::{Monogram, Tint};
use super::super::states::ServerStates;
use super::{ConnectionBadge, FieldView, field_view, server_items};
use crate::i18n::{ConnectionText, Lang, LibraryLabel, LibraryText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Onglet « Vos serveurs ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryView {
    /// "{n} servers arranged in {m} folders. Drag a card to
    /// move it."
    pub summary: String,
    /// Tri choisi (F177).
    pub sort: SortMode,
    /// "Favorites", absent without a favorite (F173).
    pub favorites: Vec<LibraryCard>,
    /// Folders, in creation order.
    pub folders: Vec<FolderView>,
    /// « Sans dossier ».
    pub unfiled: Vec<LibraryCard>,
}

/// Dossier (F176).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderView {
    /// Dossier.
    pub id: FolderId,
    /// Nom.
    pub name: String,
    /// Color, one of the five tints.
    pub color: Tint,
    /// Collapsed: its cards are not shown.
    pub collapsed: bool,
    /// « {n} serveurs ».
    pub count: String,
    /// Cards, sorted.
    pub cards: Vec<LibraryCard>,
    /// Its menu is open.
    pub menu_open: bool,
    /// Its name is a field.
    pub renaming: Option<RenamingView>,
}

/// Name of a folder being renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamingView {
    /// Name field ([`Field::FolderName`](super::super::intent::Field)).
    pub name: FieldView,
    /// Refused name.
    pub error: Option<String>,
}

/// Card of a server (F174); a click opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCard {
    /// Serveur.
    pub server: ServerId,
    /// Initials and tint (F160).
    pub monogram: Monogram,
    /// Picture of the server, once in memory; the last one kept for a
    /// server not connected (F363).
    pub photo: Option<PhotoKey>,
    /// Name, or address before the first connection.
    pub name: String,
    /// "{n} unread · @ {m}", "Up to date", or the state of a server that
    /// is not connected.
    pub meta: String,
    /// At least one unread mention: the line is highlighted.
    pub mentioned: bool,
    /// State pill.
    pub badge: ConnectionBadge,
    /// "{n} in voice" when a voice is in progress.
    pub in_voice: Option<String>,
    /// Favorite: the star is filled (F175).
    pub favorite: bool,
}

/// The tab, from the arrangement and the state of the servers.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> LibraryView {
    let lang = model.lang();
    let library = &model.shelf.library;
    let online: Vec<Option<&ServerState>> = model
        .slots
        .iter()
        .map(|slot| slot.is_online().then(|| states.state(slot.id)).flatten())
        .collect();
    let entries: Vec<Entry> = model
        .slots
        .iter()
        .zip(&online)
        .map(|(slot, state)| Entry {
            address: slot.saved.address.clone(),
            name: server_items::name(slot, states.state(slot.id)),
            reach: state.map_or(Reach::Unreachable, |state| {
                Reach::Online(home::server_activity(state, model.counting(slot.id)))
            }),
        })
        .collect();
    let arrangement = library.arrange(&entries);
    let shown = |index: &usize| {
        let slot = &model.slots[*index];
        card(model, slot, &entries[*index], online[*index], library)
    };
    LibraryView {
        summary: LibraryText::Summary {
            servers: model.slots.len(),
            folders: library.folders().len(),
        }
        .text(lang),
        sort: library.sort(),
        favorites: arrangement.favorites.iter().map(shown).collect(),
        folders: arrangement
            .folders
            .iter()
            .filter_map(|(id, cards)| {
                let cards = cards.iter().map(shown).collect();
                library
                    .folder(*id)
                    .map(|folder| folder_view(model, folder, cards, lang))
            })
            .collect(),
        unfiled: arrangement.unfiled.iter().map(shown).collect(),
    }
}

fn folder_view(
    model: &AppModel,
    folder: &Folder,
    cards: Vec<LibraryCard>,
    lang: Lang,
) -> FolderView {
    let renaming = model
        .shelf
        .renaming
        .as_ref()
        .filter(|renaming| renaming.folder == folder.id)
        .map(|renaming| RenamingView {
            name: field_view(&renaming.name),
            error: renaming
                .invalid
                .then(|| LibraryLabel::FolderNameInvalid.text(lang).to_owned()),
        });
    FolderView {
        id: folder.id,
        name: folder.name.as_str().to_owned(),
        color: folder.color,
        collapsed: folder.collapsed,
        count: LibraryText::FolderCount(cards.len()).text(lang),
        cards,
        menu_open: model.shelf.menu == Some(folder.id),
        renaming,
    }
}

/// Card of a server; `online` is its state if connected.
fn card(
    model: &AppModel,
    slot: &Slot,
    entry: &Entry,
    online: Option<&ServerState>,
    library: &Library,
) -> LibraryCard {
    let lang = model.lang();
    let (meta, mentioned) = match entry.reach {
        Reach::Online(activity) => meta(activity, lang),
        Reach::Unreachable => (
            ConnectionText::Status(slot.status.clone(), model.zone).text(lang),
            false,
        ),
    };
    LibraryCard {
        server: slot.id,
        monogram: Monogram::of(&entry.name),
        photo: model.server_photo_key(slot, online),
        name: entry.name.clone(),
        meta,
        mentioned,
        badge: server_items::connection_badge(&slot.status),
        in_voice: online
            .map(home::in_voice)
            .filter(|count| *count > 0)
            .map(|count| LibraryText::InVoice(count).text(lang)),
        favorite: library.is_favorite(&entry.address),
    }
}

/// Row of a connected card, and whether it carries a mention (F174).
fn meta(activity: Activity, lang: Lang) -> (String, bool) {
    let mentions = activity.personal + activity.everyone;
    if !activity.has_unread() {
        return (LibraryLabel::UpToDate.text(lang).to_owned(), false);
    }
    let text = LibraryText::Activity {
        unread: activity.unread,
        mentions,
    }
    .text(lang);
    (text, mentions > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(personal: u64, everyone: u64, unread: u64) -> Activity {
        Activity {
            personal,
            everyone,
            unread,
            direct: 0,
            direct_mentions: 0,
        }
    }

    /// F174: "{n} unread · @ {m}", or "Up to date", in both
    /// languages; a mention, personal or `@all`, highlights the line.
    #[test]
    fn card_lines() {
        let line = |activity, lang| meta(activity, lang);
        assert_eq!(line(activity(0, 0, 0), Lang::Fr), ("À jour".into(), false));
        assert_eq!(
            line(activity(0, 0, 0), Lang::En),
            ("Up to date".into(), false)
        );
        assert_eq!(
            line(activity(0, 0, 3), Lang::Fr),
            ("3 non lus".into(), false)
        );
        assert_eq!(
            line(activity(0, 0, 1), Lang::Fr),
            ("1 non lu".into(), false)
        );
        assert_eq!(
            line(activity(1, 1, 5), Lang::Fr),
            ("5 non lus · @ 2".into(), true)
        );
        assert_eq!(
            line(activity(0, 1, 5), Lang::En),
            ("5 unread · @ 1".into(), true)
        );
    }

    /// F173: the sentence under the title, in singular and plural.
    #[test]
    fn summary_line() {
        let summary = |servers, folders, lang| LibraryText::Summary { servers, folders }.text(lang);
        assert_eq!(
            summary(9, 3, Lang::Fr),
            "9 serveurs rangés dans 3 dossiers. Glissez une carte pour la déplacer."
        );
        assert_eq!(
            summary(1, 1, Lang::Fr),
            "1 serveur rangé dans 1 dossier. Glissez une carte pour la déplacer."
        );
        assert_eq!(
            summary(1, 0, Lang::En),
            "1 server sorted in 0 folders. Drag a card to move it."
        );
        assert_eq!(LibraryText::FolderCount(2).text(Lang::Fr), "2 serveurs");
        assert_eq!(LibraryText::FolderCount(1).text(Lang::En), "1 server");
    }
}
