//! The same journeys against the library of the server and against the
//! source of the tests, through the code that calls a source (`catalog`):
//! "the most sent" first, a search folded and by start of word, pages of
//! `GIF_PAGE_SIZE` by cursor without repeat nor hole when a GIF comes or
//! goes between two pages, unreadable or foreign cursors, unknown or
//! removed GIFs.

use std::collections::HashSet;

use disvoice_protocol::{
    ErrorCode, FileSize, GIF_PAGE_SIZE, GifCursor, GifId, GifName, PixelSize, SearchQuery,
};
use sha2::{Digest, Sha256};

use super::catalog::{page, pick};
use super::intake::{GifEntry, GifIntake};
use super::source::GifSource;
use super::test_source::TestSource;
use super::{Library, LibraryAdmin};
use crate::files::BlobHash;
use crate::storage::Database;

/// A source whose GIFs a test puts and takes out.
trait Shelf {
    /// The source.
    type Source: GifSource;
    fn source(&self) -> &Self::Source;
    /// Adds a GIF named `name` sent `sends` times (at least once).
    async fn put(&self, name: &str, sends: u64) -> GifId;
    /// Removes a GIF.
    async fn take_out(&self, id: &GifId);
}

impl Shelf for TestSource {
    type Source = TestSource;
    fn source(&self) -> &TestSource {
        self
    }
    async fn put(&self, name: &str, sends: u64) -> GifId {
        self.add(name, sends)
    }
    async fn take_out(&self, id: &GifId) {
        self.remove(id);
    }
}

/// The library of the server on an in-memory database.
struct LibraryShelf {
    database: Database,
    library: Library,
}

impl LibraryShelf {
    fn new() -> Self {
        let database = Database::in_memory().unwrap();
        let library = Library::new(database.clone());
        Self { database, library }
    }
}

fn hash_of(text: &str) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    BlobHash::finish(hasher)
}

impl Shelf for LibraryShelf {
    type Source = Library;
    fn source(&self) -> &Library {
        &self.library
    }
    async fn put(&self, name: &str, sends: u64) -> GifId {
        let entry = GifEntry {
            name: GifName::new(name).unwrap(),
            file: hash_of(name),
            thumbnail: hash_of(&format!("{name} thumbnail")),
            size: FileSize::new(10).unwrap(),
            width: PixelSize::new(4).unwrap(),
            height: PixelSize::new(3).unwrap(),
        };
        let entered = entry.clone();
        self.database
            .call(move |store| {
                for _ in 0..sends.max(1) {
                    store.admit_gif(&entered).unwrap();
                }
            })
            .await
            .unwrap();
        // Its identifier, found by name among all the GIFs.
        let all = every(self.source(), None).await;
        let found = all.into_iter().find(|(_, found)| found == name);
        found.unwrap().0
    }
    async fn take_out(&self, id: &GifId) {
        let id = id.clone();
        self.database
            .call(move |store| store.remove_gif(&id).unwrap())
            .await
            .unwrap();
    }
}

fn query(text: &str) -> Option<SearchQuery> {
    Some(SearchQuery::new(text).unwrap())
}

/// All the GIFs of a listing, page after page: identifiers and names.
async fn every<G: GifSource>(source: &G, query: Option<SearchQuery>) -> Vec<(GifId, String)> {
    let mut all = Vec::new();
    let mut cursor = None;
    loop {
        let found = page(source, query.clone(), cursor).await.unwrap();
        assert!(found.items.len() <= GIF_PAGE_SIZE);
        all.extend(
            found
                .items
                .into_iter()
                .map(|g| (g.id, g.name.as_str().to_owned())),
        );
        match found.next {
            Some(next) => cursor = Some(next),
            None => return all,
        }
    }
}

async fn names<G: GifSource>(source: &G, query: Option<SearchQuery>) -> Vec<String> {
    every(source, query)
        .await
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

async fn most_sent_first<S: Shelf>(shelf: S) {
    shelf.put("rarement", 1).await;
    shelf.put("souvent", 3).await;
    shelf.put("parfois", 2).await;
    let order = names(shelf.source(), None).await;
    assert_eq!(order, ["souvent", "parfois", "rarement"]);
}

async fn search_is_folded_and_by_word_start<S: Shelf>(shelf: S) {
    shelf.put("Chat qui danse", 1).await;
    shelf.put("Chien", 2).await;
    shelf.put("Éléphant rose", 1).await;
    let source = shelf.source();
    assert_eq!(names(source, query("chat")).await, ["Chat qui danse"]);
    assert_eq!(names(source, query("ELEPH")).await, ["Éléphant rose"]);
    assert_eq!(names(source, query("dan")).await, ["Chat qui danse"]);
    assert!(names(source, query("anse")).await.is_empty());
    assert_eq!(
        names(source, query("ch")).await,
        ["Chien", "Chat qui danse"]
    );
    assert!(names(source, query("x")).await.is_empty(), "one letter");
}

/// 60 GIFs: pages of 24, 24 and 12, each GIF once.
async fn sixty_gifs_in_three_pages<S: Shelf>(shelf: S) {
    for index in 0..60 {
        shelf.put(&format!("gif {index:02}"), 1).await;
    }
    let source = shelf.source();
    let first = page(source, None, None).await.unwrap();
    let second = page(source, None, first.next.clone()).await.unwrap();
    let third = page(source, None, second.next.clone()).await.unwrap();
    let sizes = [first.items.len(), second.items.len(), third.items.len()];
    assert_eq!(sizes, [24, 24, 12]);
    assert!(third.next.is_none());
    let all: HashSet<String> = [first, second, third]
        .into_iter()
        .flat_map(|page| page.items.into_iter().map(|gif| gif.id.as_str().to_owned()))
        .collect();
    assert_eq!(all.len(), 60);
}

/// Between two pages a GIF of the next page leaves and a new one comes:
/// nothing of the first page comes back, nothing that stayed is missed.
async fn pages_survive_changes<S: Shelf>(shelf: S) {
    for index in 0..30 {
        shelf.put(&format!("gif {index:02}"), 1).await;
    }
    let source = shelf.source();
    let before = every(source, None).await;
    let first = page(source, None, None).await.unwrap();
    let gone = before[GIF_PAGE_SIZE + 1].0.clone();
    shelf.take_out(&gone).await;
    shelf.put("nouveau", 1).await;
    let rest = every_after(source, first.next.clone()).await;
    let shown: Vec<GifId> = first.items.iter().map(|gif| gif.id.clone()).collect();
    assert!(rest.iter().all(|id| !shown.contains(id)), "no repeat");
    for (id, _) in &before {
        let seen = shown.contains(id) || rest.contains(id);
        assert!(seen || *id == gone, "no hole");
    }
    assert!(!rest.contains(&gone));
}

async fn every_after<G: GifSource>(source: &G, mut cursor: Option<GifCursor>) -> Vec<GifId> {
    let mut all = Vec::new();
    while let Some(next) = cursor {
        let found = page(source, None, Some(next)).await.unwrap();
        all.extend(found.items.into_iter().map(|gif| gif.id));
        cursor = found.next;
    }
    all
}

async fn foreign_cursors_are_malformed<S: Shelf>(shelf: S) {
    for index in 0..30 {
        shelf.put(&format!("chat {index:02}"), 1).await;
        shelf.put(&format!("chien {index:02}"), 1).await;
    }
    let source = shelf.source();
    let popular = page(source, None, None).await.unwrap().next;
    let cats = page(source, query("chat"), None).await.unwrap().next;
    assert!(popular.is_some() && cats.is_some());
    let malformed = Err(ErrorCode::MalformedMessage);
    let dogs = page(source, query("chien"), cats.clone()).await.map(|_| ());
    assert_eq!(dogs, malformed, "a search's cursor for another");
    let mixed = page(source, query("chat"), popular).await.map(|_| ());
    assert_eq!(mixed, malformed, "the most sent's cursor for a search");
    let back = page(source, None, cats).await.map(|_| ());
    assert_eq!(back, malformed, "a search's cursor for the most sent");
    let garbage = Some(GifCursor::new("zzz_garbage").unwrap());
    let unreadable = page(source, None, garbage).await.map(|_| ());
    assert_eq!(unreadable, malformed);
}

async fn unknown_and_removed_gifs_are_not_found<S: Shelf>(shelf: S) {
    let kept = shelf.put("gardé", 1).await;
    let removed = shelf.put("retiré", 1).await;
    shelf.take_out(&removed).await;
    let source = shelf.source();
    let found = pick(source, kept.clone()).await.unwrap();
    assert_eq!(found.item.id, kept);
    assert_eq!(found.item.name.as_str(), "gardé");
    let gone = pick(source, removed).await.map(|_| ());
    assert_eq!(gone, Err(ErrorCode::NotFound));
    let unknown = pick(source, GifId::new("inconnu").unwrap())
        .await
        .map(|_| ());
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    assert_eq!(names(source, None).await, ["gardé"]);
}

#[tokio::test]
async fn most_sent_first_on_the_test_source() {
    most_sent_first(TestSource::default()).await;
}

#[tokio::test]
async fn most_sent_first_on_the_library() {
    most_sent_first(LibraryShelf::new()).await;
}

#[tokio::test]
async fn search_is_folded_and_by_word_start_on_the_test_source() {
    search_is_folded_and_by_word_start(TestSource::default()).await;
}

#[tokio::test]
async fn search_is_folded_and_by_word_start_on_the_library() {
    search_is_folded_and_by_word_start(LibraryShelf::new()).await;
}

#[tokio::test]
async fn sixty_gifs_in_three_pages_on_the_test_source() {
    sixty_gifs_in_three_pages(TestSource::default()).await;
}

#[tokio::test]
async fn sixty_gifs_in_three_pages_on_the_library() {
    sixty_gifs_in_three_pages(LibraryShelf::new()).await;
}

#[tokio::test]
async fn pages_survive_changes_on_the_test_source() {
    pages_survive_changes(TestSource::default()).await;
}

#[tokio::test]
async fn pages_survive_changes_on_the_library() {
    pages_survive_changes(LibraryShelf::new()).await;
}

#[tokio::test]
async fn foreign_cursors_are_malformed_on_the_test_source() {
    foreign_cursors_are_malformed(TestSource::default()).await;
}

#[tokio::test]
async fn foreign_cursors_are_malformed_on_the_library() {
    foreign_cursors_are_malformed(LibraryShelf::new()).await;
}

#[tokio::test]
async fn unknown_and_removed_gifs_are_not_found_on_the_test_source() {
    unknown_and_removed_gifs_are_not_found(TestSource::default()).await;
}

#[tokio::test]
async fn unknown_and_removed_gifs_are_not_found_on_the_library() {
    unknown_and_removed_gifs_are_not_found(LibraryShelf::new()).await;
}
