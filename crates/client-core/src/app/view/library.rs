//! Onglet « Vos serveurs » (F173 à F178) : sections et cartes, telles que
//! le rangement ([`Library::arrange`]) les a triées.

use super::super::home::{self, Activity, Reach};
use super::super::library::{Entry, Folder, FolderId, Library, SortMode};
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
    /// « {n} serveurs rangés dans {m} dossiers. Glissez une carte pour la
    /// déplacer. »
    pub summary: String,
    /// Tri choisi (F177).
    pub sort: SortMode,
    /// « Favoris », absent sans favori (F173).
    pub favorites: Vec<LibraryCard>,
    /// Dossiers, dans l'ordre de création.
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
    /// Couleur, une des cinq teintes.
    pub color: Tint,
    /// Replié : ses cartes ne sont pas montrées.
    pub collapsed: bool,
    /// « {n} serveurs ».
    pub count: String,
    /// Cartes, triées.
    pub cards: Vec<LibraryCard>,
    /// Son menu est ouvert.
    pub menu_open: bool,
    /// Son nom est un champ.
    pub renaming: Option<RenamingView>,
}

/// Nom d'un dossier en renommage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamingView {
    /// Champ du nom ([`Field::FolderName`](super::super::intent::Field)).
    pub name: FieldView,
    /// Nom refusé.
    pub error: Option<String>,
}

/// Carte d'un serveur (F174) ; un clic l'ouvre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCard {
    /// Serveur.
    pub server: ServerId,
    /// Initiales et teinte (F160).
    pub monogram: Monogram,
    /// Nom, ou adresse avant la première connexion.
    pub name: String,
    /// « {n} non lus · @ {m} », « À jour », ou l'état d'un serveur qui
    /// n'est pas connecté.
    pub meta: String,
    /// Au moins une mention non lue : la ligne est mise en avant.
    pub mentioned: bool,
    /// Pastille d'état.
    pub badge: ConnectionBadge,
    /// « {n} en vocal » quand un vocal est en cours.
    pub in_voice: Option<String>,
    /// Favori : l'étoile est pleine (F175).
    pub favorite: bool,
}

/// L'onglet, d'après le rangement et l'état des serveurs.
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
                Reach::Online(home::server_activity(state, model.interface.reply_notice))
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

/// Carte d'un serveur ; `online` est son état s'il est connecté.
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

/// Ligne d'une carte connectée, et si elle porte une mention (F174).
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
        }
    }

    /// F174 : « {n} non lus · @ {m} », ou « À jour », dans les deux
    /// langues ; une mention, personnelle ou `@tous`, met la ligne en avant.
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

    /// F173 : la phrase sous le titre, au singulier et au pluriel.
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
