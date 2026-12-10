//! Search (F222, F224): results that follow deletions and
//! edits, click that jumps or that the server refuses, results
//! requested again when what I can read changes, excerpts and spoilers.

use disvoice_protocol::{ErrorCode, HistoryMode, Role, ServerMessage};

use super::pins::{DONE, MORE, SERVER, opened, refuse};
use super::search::{found, items, results, search, search_request, shown, written};
use super::{ANNONCES, DISCUSSION, channel, history_anchor, message_id};
use crate::app::command::Purpose;
use crate::app::intent::{Intent, SearchIntent, SearchScopeChoice};
use crate::app::view::{ExcerptLook, SearchBody, SideView};

/// F224: a deleted result disappears from the displayed list.
#[test]
fn a_deleted_result_disappears() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 120], DONE));
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    assert_eq!(found(&harness), [120]);
}

/// F224: an edited result that still matches shows its new
/// text; if it no longer matches, it disappears.
#[test]
fn an_edited_result_follows_its_new_text() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "ete");
    harness.message(SERVER, results(&[160, 120], DONE));
    let edited = |id, body| ServerMessage::MessageEdited {
        message: written(id, ANNONCES, body),
    };
    harness.message(SERVER, edited(160, "Bel ÉTÉ"));
    let first = &items(&harness)[0];
    let text: String = first
        .excerpt
        .iter()
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(text, "Bel ÉTÉ");
    assert_eq!(first.excerpt[1].look, ExcerptLook::Highlight);
    harness.message(SERVER, edited(120, "Un hiver"));
    assert_eq!(found(&harness), [160]);
}

/// F222, F193: a word found only in a spoiler is not
/// highlighted and the spoiler stays hidden as in the thread (emoji included);
/// a visible word is.
#[test]
fn a_word_in_a_spoiler_is_not_highlighted() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![
                written(160, ANNONCES, "Un ||été 🌞|| caché"),
                written(150, ANNONCES, "**Été** et ||été||"),
            ],
            state: DONE,
        },
    );
    let looks = |index: usize| {
        items(&harness)[index]
            .excerpt
            .iter()
            .map(|part| (part.text.clone(), part.look))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        looks(0),
        [
            ("Un ".to_owned(), ExcerptLook::Text),
            ("xxx x".to_owned(), ExcerptLook::Spoiler),
            (" caché".to_owned(), ExcerptLook::Text),
        ]
    );
    assert_eq!(
        looks(1),
        [
            ("Été".to_owned(), ExcerptLook::Highlight),
            (" et ".to_owned(), ExcerptLook::Text),
            ("xxx".to_owned(), ExcerptLook::Spoiler),
        ]
    );
}

/// F214, F222: clicking a result jumps to the message, opening its
/// channel; the results stay.
#[test]
fn a_click_jumps_to_the_result() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    search(&mut harness, "été");
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![written(30, DISCUSSION, "été")],
            state: DONE,
        },
    );
    let commands = harness.intent(items(&harness)[0].jump.clone());
    assert_eq!(
        history_anchor(&commands).map(|(channel, _)| channel),
        Some(channel(DISCUSSION))
    );
    assert_eq!(harness.model.current(), Some((SERVER, channel(DISCUSSION))));
    assert_eq!(found(&harness), [30]);
}

/// F224: a result that became unreadable at the time of the click: no jump,
/// "This message is no longer available.", and the result is removed.
#[test]
fn a_refused_jump_removes_the_result() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 40], DONE));
    let commands = harness.intent(items(&harness)[1].jump.clone());
    assert!(history_anchor(&commands).is_some());
    refuse(
        &mut harness,
        Purpose::Jump(channel(ANNONCES), message_id(40)),
        ErrorCode::NotFound,
    );
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce message n'est plus disponible.")
    );
    assert_eq!(found(&harness), [160]);
}

/// F224: a channel made reserved where I stay invited to the voice: the jump
/// is refused for lack of rights, the result is removed the same way.
#[test]
fn a_jump_refused_for_rights_removes_the_result() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 40], DONE));
    harness.intent(items(&harness)[1].jump.clone());
    refuse(
        &mut harness,
        Purpose::Jump(channel(ANNONCES), message_id(40)),
        ErrorCode::Forbidden,
    );
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce message n'est plus disponible.")
    );
    assert_eq!(found(&harness), [160]);
}

/// F224: searched in "This channel", which disappears from my layout:
/// it can no longer be requested, the results close. The client
/// does not itself conclude "No results.".
#[test]
fn a_search_in_a_lost_channel_closes() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 120], DONE));
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let kept = state
        .channels()
        .iter()
        .filter(|info| info.id != channel(ANNONCES))
        .cloned()
        .collect();
    let commands = harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels: kept,
        },
    );
    assert_eq!(search_request(&commands), None);
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F223, F224: a channel made reserved disappears from my layout: the
/// search is relaunched, its old results removed, and only what
/// the server returns is displayed. Same layout: nothing is requested again.
#[test]
fn results_of_a_lost_channel_are_dropped() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 120], DONE));
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let channels = state.channels().to_vec();
    let layout = |channels| ServerMessage::LayoutChanged {
        categories: categories.clone(),
        channels,
    };
    let same = harness.message(SERVER, layout(channels.clone()));
    assert_eq!(search_request(&same), None);
    assert_eq!(found(&harness), [160, 120]);
    let kept = channels
        .iter()
        .filter(|info| info.id != channel(ANNONCES))
        .cloned()
        .collect();
    let commands = harness.message(SERVER, layout(kept));
    assert!(search_request(&commands).is_some());
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![written(30, DISCUSSION, "été")],
            state: DONE,
        },
    );
    assert_eq!(found(&harness), [30]);
}

/// F224: a channel's history setting changes, or the view is
/// refreshed: the search is relaunched, and a page of the old
/// search, late, is ignored.
#[test]
fn the_search_is_sent_again_when_access_changes() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160, 120], MORE));
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.history = HistoryMode::Full;
        }
    }
    let commands = harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    assert_eq!(
        search_request(&commands).map(|(.., before, _)| before),
        Some(None)
    );
    harness.message(SERVER, results(&[160, 120], MORE));
    assert_eq!(found(&harness), [160, 120]);
    // View refreshed during a next page: that one, late, is
    // ignored; the relaunch goes out on its arrival.
    let snapshot = super::welcome("Un", Role::Member).server;
    search_request(&harness.intent(Intent::Search(SearchIntent::More))).unwrap();
    let refreshed = harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(search_request(&refreshed), None);
    let commands = harness.message(SERVER, results(&[40], DONE));
    assert_eq!(
        search_request(&commands).map(|(.., before, _)| before),
        Some(None)
    );
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    harness.message(SERVER, results(&[120], DONE));
    assert_eq!(found(&harness), [120]);
}
