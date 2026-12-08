//! Tests purs du rangement (F173 à F179), sans disque : chaque opération,
//! les trois tris, les dépôts ; le fichier dans `file.rs`.

mod drops;
mod file;
mod sort;

use super::super::home::{Activity, Reach};
use super::super::monogram::Tint;
use super::{Destination, Entry, FolderName, FolderNameError, Library, Section, SortMode};
use crate::address::ServerAddress;

/// Adresse de test.
fn address(name: &str) -> ServerAddress {
    format!("{name}.example.org").parse().unwrap()
}

/// Serveurs ajoutés, dans l'ordre de la liste.
fn known(names: &[&str]) -> Vec<ServerAddress> {
    names.iter().map(|name| address(name)).collect()
}

fn name(text: &str) -> FolderName {
    FolderName::new(text).unwrap()
}

/// Serveur connecté sans non-lu, nommé comme son adresse.
fn quiet(name: &str) -> Entry {
    online(name, Activity::default())
}

fn online(name: &str, activity: Activity) -> Entry {
    Entry {
        address: address(name),
        name: name.to_owned(),
        reach: Reach::Online(activity),
    }
}

/// Noms des cartes aux places données.
fn names(entries: &[Entry], places: &[usize]) -> Vec<String> {
    places
        .iter()
        .map(|place| entries[*place].name.clone())
        .collect()
}

/// F176 : 1 à 32 caractères, sur une ligne, sans blancs autour.
#[test]
fn folder_names_are_checked() {
    assert_eq!(name("  Jeux ").as_str(), "Jeux");
    assert_eq!(name(&"é".repeat(32)).as_str(), "é".repeat(32));
    assert_eq!(FolderName::new(""), Err(FolderNameError::Empty));
    assert_eq!(FolderName::new("   "), Err(FolderNameError::Empty));
    assert_eq!(
        FolderName::new(&"a".repeat(33)),
        Err(FolderNameError::TooLong)
    );
    assert_eq!(
        FolderName::new("Jeux\nTravail"),
        Err(FolderNameError::MultiLine)
    );
    assert_eq!(FolderName::new("a\tb"), Err(FolderNameError::MultiLine));
    assert_eq!(
        FolderName::new("Jeux\u{2028}Travail"),
        Err(FolderNameError::MultiLine)
    );
    assert_eq!(
        FolderName::new("Jeux\u{2029}Travail"),
        Err(FolderNameError::MultiLine)
    );
}

/// F175 : l'étoile ajoute aux favoris puis en retire ; un favori reste
/// dans son dossier et apparaît dans les deux sections.
#[test]
fn a_favorite_stays_in_its_folder() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b"]);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    library.toggle_favorite(&servers[0]);
    assert!(library.is_favorite(&servers[0]));
    let entries = [quiet("a"), quiet("b")];
    let arranged = library.arrange(&entries);
    assert_eq!(arranged.favorites, [0]);
    assert_eq!(arranged.folders, [(jeux, vec![0])]);
    assert_eq!(arranged.unfiled, [1]);
    library.toggle_favorite(&servers[0]);
    assert!(!library.is_favorite(&servers[0]));
    assert!(library.arrange(&entries).favorites.is_empty());
    assert_eq!(library.folder_of(&servers[0]), Some(jeux));
}

/// F176 : créer, renommer, colorer, replier, supprimer ; les serveurs d'un
/// dossier supprimé reviennent dans « Sans dossier ».
#[test]
fn folders_are_created_renamed_colored_collapsed_and_deleted() {
    let mut library = Library::default();
    let first = library.create_folder(name("Nouveau dossier"));
    let second = library.create_folder(name("Nouveau dossier"));
    assert_ne!(first, second, "deux dossiers peuvent porter le même nom");
    assert_ne!(
        library.folder(first).unwrap().color,
        library.folder(second).unwrap().color
    );
    assert!(!library.folder(first).unwrap().collapsed);
    assert!(library.rename_folder(first, name("Jeux")));
    assert!(!library.rename_folder(first, name("Jeux")), "même nom");
    assert_eq!(library.folder(first).unwrap().name.as_str(), "Jeux");
    assert!(library.set_color(first, Tint::Violet));
    assert!(!library.set_color(first, Tint::Violet));
    assert_eq!(library.folder(first).unwrap().color, Tint::Violet);
    assert!(library.toggle_collapsed(first));
    assert!(library.folder(first).unwrap().collapsed);
    let servers = known(&["a"]);
    library.drop_server(&servers[0], Destination::Folder(first), &servers);
    assert!(library.delete_folder(first));
    assert!(!library.delete_folder(first), "déjà supprimé");
    assert_eq!(library.folder_of(&servers[0]), None);
    assert_eq!(library.arrange(&[quiet("a")]).unfiled, [0]);
    assert_eq!(library.folders().len(), 1);
}

/// F176 : un serveur est dans un dossier au plus ; le déposer ailleurs le
/// sort du premier.
#[test]
fn a_server_is_in_one_folder_at_most() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let travail = library.create_folder(name("Travail"));
    let servers = known(&["a"]);
    let (_, moved) = library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    assert!(moved);
    let (_, moved) = library.drop_server(&servers[0], Destination::Folder(travail), &servers);
    assert!(moved);
    let arranged = library.arrange(&[quiet("a")]);
    assert_eq!(arranged.folders, [(jeux, vec![]), (travail, vec![0])]);
    assert!(arranged.unfiled.is_empty());
    let (_, moved) = library.drop_server(&servers[0], Destination::Unfiled, &servers);
    assert!(moved);
    assert_eq!(library.folder_of(&servers[0]), None);
}

/// F178 : la zone de dépôt crée un dossier qui contient la carte.
#[test]
fn the_drop_zone_creates_a_folder() {
    let mut library = Library::default();
    let servers = known(&["a", "b"]);
    let (created, changed) = library.drop_server(
        &servers[1],
        Destination::NewFolder(name("Nouveau dossier")),
        &servers,
    );
    assert!(changed);
    let created = created.unwrap();
    assert_eq!(library.folder_of(&servers[1]), Some(created));
    assert_eq!(library.folders().len(), 1);
}

/// F178 : hors ordre manuel, déposer sur une carte range seulement dans
/// sa section ; sur un favori, rien ne change.
#[test]
fn dropping_on_a_card_outside_manual_order_only_files_it() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b", "c"]);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    let drop_on_a = |section| Destination::Card(servers[0].clone(), section);
    let (_, changed) = library.drop_server(&servers[2], drop_on_a(Section::Folder(jeux)), &servers);
    assert!(changed);
    assert_eq!(library.folder_of(&servers[2]), Some(jeux));
    let (_, changed) = library.drop_server(&servers[1], drop_on_a(Section::Favorites), &servers);
    assert!(!changed, "« Favoris » n'est pas un dossier");
    assert_eq!(library.manual_order(&servers), servers, "ordre inchangé");
}

/// F178 : en ordre manuel, la carte se place juste avant celle où elle est
/// déposée, et prend sa section.
#[test]
fn dropping_on_a_card_in_manual_order_places_it_before() {
    let mut library = Library::default();
    library.set_sort(SortMode::Manual);
    let servers = known(&["a", "b", "c"]);
    let before = |target: usize| Destination::Card(servers[target].clone(), Section::Unfiled);
    let (_, changed) = library.drop_server(&servers[2], before(0), &servers);
    assert!(changed);
    assert_eq!(library.manual_order(&servers), known(&["c", "a", "b"]));
    let entries = [quiet("a"), quiet("b"), quiet("c")];
    assert_eq!(
        names(&entries, &library.arrange(&entries).unfiled),
        ["c", "a", "b"]
    );
    let (_, changed) = library.drop_server(&servers[2], before(0), &servers);
    assert!(!changed, "déjà juste avant");
    let (_, changed) = library.drop_server(&servers[0], before(0), &servers);
    assert!(!changed, "sur elle-même");
    // Déposée sur une carte d'un dossier, elle y entre aussi.
    let jeux = library.create_folder(name("Jeux"));
    library.drop_server(&servers[1], Destination::Folder(jeux), &servers);
    let on_b = Destination::Card(servers[1].clone(), Section::Folder(jeux));
    library.drop_server(&servers[0], on_b, &servers);
    assert_eq!(library.folder_of(&servers[0]), Some(jeux));
    assert_eq!(library.manual_order(&servers), known(&["c", "a", "b"]));
}

/// F179 : un serveur retiré disparaît du rangement ; un serveur ajouté
/// arrive dans « Sans dossier », en fin d'ordre manuel ; un serveur
/// inconnu ne se range pas.
#[test]
fn removed_and_added_servers() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b"]);
    library.set_sort(SortMode::Manual);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    library.toggle_favorite(&servers[0]);
    library.drop_server(
        &servers[1],
        Destination::Card(servers[0].clone(), Section::Folder(jeux)),
        &servers,
    );
    assert!(library.forget(&servers[0]));
    assert!(!library.forget(&servers[0]), "déjà oublié");
    assert!(!library.is_favorite(&servers[0]));
    assert_eq!(library.folder_of(&servers[0]), None);
    let now = known(&["b", "c"]);
    assert_eq!(library.manual_order(&now), now, "c arrive en dernier");
    let arranged = library.arrange(&[quiet("b"), quiet("c")]);
    assert_eq!(arranged.folders, [(jeux, vec![0])]);
    assert_eq!(arranged.unfiled, [1]);
    let stranger = address("x");
    let (_, changed) = library.drop_server(&stranger, Destination::Folder(jeux), &now);
    assert!(!changed);
    assert_eq!(library.folder_of(&stranger), None);
}
