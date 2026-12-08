//! F177 : les trois tris, avec leurs égalités, appliqués dans chaque
//! section.

use super::super::super::home::{Activity, Reach};
use super::{Library, SortMode, address, known, name, names, online, quiet};
use crate::app::library::{Destination, Entry};

fn activity(personal: u64, everyone: u64, unread: u64) -> Activity {
    Activity {
        personal,
        everyone,
        unread,
    }
}

fn offline(name: &str) -> Entry {
    Entry {
        address: address(name),
        name: name.to_owned(),
        reach: Reach::Unreachable,
    }
}

/// Toutes les cartes sont « Sans dossier » : l'ordre de la section est
/// celui du tri.
fn sorted(library: &Library, entries: &[Entry]) -> Vec<String> {
    names(entries, &library.arrange(entries).unfiled)
}

/// « Activité » (par défaut) : mentions personnelles, puis `@tous`, puis
/// non-lus, puis nom ; les serveurs non connectés en dernier, par nom.
#[test]
fn activity_puts_mentions_first_and_offline_servers_last() {
    let library = Library::default();
    assert_eq!(library.sort(), SortMode::Activity);
    let entries = [
        offline("zulu"),
        online("calme", activity(0, 0, 0)),
        online("bavard", activity(0, 0, 50)),
        online("tous", activity(0, 1, 1)),
        offline("alpha"),
        online("perso", activity(1, 0, 1)),
        online("perso-tous", activity(1, 3, 4)),
    ];
    assert_eq!(
        sorted(&library, &entries),
        [
            "perso-tous",
            "perso",
            "tous",
            "bavard",
            "calme",
            "alpha",
            "zulu"
        ]
    );
}

/// À activité égale, le nom (sans tenir compte des capitales) ; à nom
/// égal, l'ordre de la liste.
#[test]
fn activity_ties_fall_back_to_the_name_then_the_list() {
    let library = Library::default();
    let mut twin = online("Delta", activity(0, 0, 2));
    twin.address = address("delta-bis");
    let entries = [
        online("delta", activity(0, 0, 2)),
        online("Bravo", activity(0, 0, 2)),
        twin,
        online("alpha", activity(0, 0, 2)),
    ];
    let order = library.arrange(&entries).unfiled;
    assert_eq!(
        names(&entries, &order),
        ["alpha", "Bravo", "delta", "Delta"]
    );
    assert_eq!(order, [3, 1, 0, 2], "les deux « delta » gardent leur ordre");
}

/// « Nom » : par nom sans tenir compte des capitales, l'activité et l'état
/// ne comptent pas ; à nom égal, l'ordre de la liste.
#[test]
fn name_sorts_alphabetically() {
    let mut library = Library::default();
    assert!(library.set_sort(SortMode::Name));
    assert!(!library.set_sort(SortMode::Name));
    let mut twin = quiet("bravo");
    twin.address = address("bravo-bis");
    let entries = [
        online("charlie", activity(5, 0, 5)),
        offline("Alpha"),
        quiet("bravo"),
        twin,
    ];
    let order = library.arrange(&entries).unfiled;
    assert_eq!(order, [1, 2, 3, 0]);
}

/// « Ordre manuel » : l'ordre de la liste tant que rien n'a été déplacé,
/// puis celui choisi ; l'activité ne compte pas.
#[test]
fn manual_order_follows_the_list_then_the_drops() {
    let mut library = Library::default();
    library.set_sort(SortMode::Manual);
    let entries = [quiet("b"), online("a", activity(3, 0, 3)), offline("c")];
    assert_eq!(sorted(&library, &entries), ["b", "a", "c"]);
    let servers = known(&["b", "a", "c"]);
    let on_b = Destination::Card(servers[0].clone(), super::Section::Unfiled);
    library.drop_server(&servers[2], on_b, &servers);
    assert_eq!(sorted(&library, &entries), ["c", "b", "a"]);
}

/// Le tri s'applique dans chaque section : favoris, dossiers et « Sans
/// dossier » sont chacun triés.
#[test]
fn the_sort_applies_in_each_section() {
    let mut library = Library::default();
    library.set_sort(SortMode::Name);
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["d", "c", "b", "a"]);
    for server in &servers[..2] {
        library.drop_server(server, Destination::Folder(jeux), &servers);
    }
    for server in [&servers[0], &servers[3], &servers[1]] {
        library.toggle_favorite(server);
    }
    let entries = [quiet("d"), quiet("c"), quiet("b"), quiet("a")];
    let arranged = library.arrange(&entries);
    assert_eq!(names(&entries, &arranged.favorites), ["a", "c", "d"]);
    assert_eq!(names(&entries, &arranged.folders[0].1), ["c", "d"]);
    assert_eq!(names(&entries, &arranged.unfiled), ["a", "b"]);
}
