//! Search (F220, F222): what happens around the open results —
//! reconnection, server or scope change, channel formatting
//! changed, Esc with the emoji picker open, offline server.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ChannelFormatting, SearchScope, ServerMessage};

use super::pins::{DONE, MORE, SERVER, opened};
use super::search::{found, items, results, search, search_request, shown, written};
use super::{ANNONCES, Harness, channel, saved};
use crate::app::command::Origin;
use crate::app::intent::{Field, Intent, ReactIntent, SearchIntent, SearchScopeChoice};
use crate::app::view::{SearchBody, SideView, TitleBarView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId};

const OTHER: ServerId = ServerId(2);

fn cut(harness: &mut Harness) {
    let status = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(status));
}

/// Reconnection in the real order: `Welcome` (synchronized) then
/// `Connected`. The relaunch done on synchronization is not forgotten at
/// `Connected`: its page is displayed.
fn reconnect(harness: &mut Harness) -> Vec<crate::app::command::Command> {
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    commands
}

/// Cut: the awaited page will not arrive, the search fails instead
/// of waiting endlessly; resynchronized, it is relaunched and its page
/// is displayed.
#[test]
fn a_lost_connection_fails_then_relaunches() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    cut(&mut harness);
    assert!(matches!(shown(&harness).body, SearchBody::Failed(_)));
    // Offline, "Retry" does not go out and the failure stays said.
    let retry = harness.intent(Intent::Search(SearchIntent::Retry));
    assert!(retry.is_empty());
    assert!(matches!(shown(&harness).body, SearchBody::Failed(_)));
    assert!(search_request(&reconnect(&mut harness)).is_some());
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    harness.message(SERVER, results(&[160], DONE));
    assert_eq!(found(&harness), [160]);
}

/// A search launched right after reconnection waits for the relaunch's
/// page: never two requests on the wire, and the relaunch's page
/// is not shown under the new search.
#[test]
fn a_search_after_reconnecting_waits_for_the_relaunch() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    cut(&mut harness);
    assert!(search_request(&reconnect(&mut harness)).is_some());
    assert_eq!(search_request(&search(&mut harness, "hiver")), None);
    let commands = harness.message(SERVER, results(&[160], DONE));
    assert_eq!(
        search_request(&commands).map(|(_, text, ..)| text),
        Some("hiver".to_owned())
    );
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    harness.message(SERVER, results(&[120], DONE));
    assert_eq!(found(&harness), [120]);
}

/// F222: switching to another server closes the results, even if it does not
/// show a chat (offline); back, they are no longer there.
#[test]
fn a_detour_through_another_server_closes_the_results() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    let address = "ailleurs.example.org";
    harness.model.saved.add(saved(address));
    harness
        .model
        .server_added(saved(address), Origin::Saved, Ok(OTHER));
    harness.intent(Intent::SelectServer(OTHER));
    harness.intent(Intent::SelectServer(SERVER));
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F222: changing server with a page on its way: it is ignored on
/// its arrival, and the search that was waiting its turn does not go out.
#[test]
fn a_server_change_drops_the_pending_search() {
    let mut harness = opened(Role::Member);
    assert!(search_request(&search(&mut harness, "été")).is_some());
    assert_eq!(search_request(&search(&mut harness, "hiver")), None);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(OTHER));
    let commands = harness.message(SERVER, results(&[160], DONE));
    assert_eq!(search_request(&commands), None);
    harness.intent(Intent::SelectServer(SERVER));
    assert_eq!(harness.server_view().side, SideView::Members);
    // Nothing more on its way: a new search goes out right away.
    assert!(search_request(&search(&mut harness, "été")).is_some());
}

/// F200, F222: the excerpt follows the channel's formatting; changed, it
/// is drawn again, markers included.
#[test]
fn the_excerpt_follows_the_channel_formatting() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![written(160, ANNONCES, "**été**")],
            state: MORE,
        },
    );
    let text = |harness: &Harness| -> String {
        items(harness)[0]
            .excerpt
            .iter()
            .map(|part| part.text.as_str())
            .collect()
    };
    assert_eq!(text(&harness), "été");
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.formatting = ChannelFormatting::Disabled;
        }
    }
    let commands = harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    // Same access: nothing is requested again, only the excerpt changes.
    assert_eq!(search_request(&commands), None);
    assert_eq!(text(&harness), "**été**");
}

/// Esc in the bar first closes the open emoji picker, then
/// the search.
#[test]
fn escape_closes_the_emoji_picker_first() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    search(&mut harness, "été");
    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    assert!(super::pins::chat(&harness).picker.is_some());
    harness.intent(Intent::Search(SearchIntent::Close));
    assert!(super::pins::chat(&harness).picker.is_none());
    assert!(matches!(harness.server_view().side, SideView::Search(_)));
    harness.intent(Intent::Search(SearchIntent::Close));
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F220: the changed scope also applies to the relaunch done at
/// reconnection.
#[test]
fn a_relaunch_after_reconnecting_keeps_the_new_scope() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    let server = Intent::Search(SearchIntent::Scope(SearchScopeChoice::Server));
    assert!(search_request(&harness.intent(server)).is_some());
    harness.message(SERVER, results(&[150], DONE));
    cut(&mut harness);
    assert_eq!(
        search_request(&reconnect(&mut harness)).map(|(scope, text, ..)| (scope, text)),
        Some((SearchScope::Server, "été".to_owned()))
    );
    assert!(shown(&harness).scopes[1].selected);
}

/// F220: without a displayed channel, the search cannot be relaunched; the
/// pill does not change above the results of the old scope.
#[test]
fn a_scope_change_without_a_channel_changes_nothing() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    if let Some(slot) = harness.model.slot_mut(SERVER) {
        slot.channel = None;
    }
    let server = Intent::Search(SearchIntent::Scope(SearchScopeChoice::Server));
    assert!(harness.intent(server).is_empty());
    let scopes = shown(&harness).scopes;
    assert!(scopes[0].selected && !scopes[1].selected);
    assert_eq!(found(&harness), [160]);
}

/// F228: an offline server has in the top row neither tabs nor
/// search bar; it only serves to move the window.
#[test]
fn an_offline_server_has_a_blank_title_bar() {
    let mut harness = opened(Role::Member);
    let address = "ailleurs.example.org";
    harness.model.saved.add(saved(address));
    harness
        .model
        .server_added(saved(address), Origin::Saved, Ok(OTHER));
    harness.intent(Intent::SelectServer(OTHER));
    let view = harness.view();
    assert_eq!(view.title_bar, TitleBarView::Blank);
    assert_eq!(view.title_bar.tab(), None);
    assert_eq!(view.field(Field::Search), None);
    assert_eq!(view.me, None);
}
