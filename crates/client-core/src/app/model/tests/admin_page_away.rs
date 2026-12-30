//! The administration page when I may no longer be there, or when its server
//! is away (F579).

use disvoice_protocol::{BanExpiry, GifLibraryState, Role, ServerMessage};

use super::admin_channels::rows;
use super::alerts::role;
use super::storage::{A, figures_asked, panel, read_tab, refuse, storage};
use super::{BOB, Harness, ME, SALON, channel, open_card, user, welcome};
use crate::app::command::Command;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminTab, Field, GifIntent, Intent,
    StorageIntent,
};
use crate::app::model::storage::StorageAsk;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind, StopReason};
use crate::state::ServerState;

fn page(tab: AdminTab) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    harness
}

fn status(harness: &mut Harness, status: ConnectionStatus) -> Vec<Command> {
    harness.event(A, ServerEventKind::Status(status))
}

fn away(harness: &mut Harness) {
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    status(harness, lost);
}

/// The server is back, where I am `role`.
fn back(harness: &mut Harness, role: Role) -> Vec<Command> {
    let state = ServerState::from_welcome(&welcome("Alpha", role));
    harness.states.servers.insert(A, state);
    let mut commands = harness.event(A, ServerEventKind::Synchronized);
    commands.extend(status(harness, ConnectionStatus::Connected));
    commands
}

/// The page closes with the role, the card over it too; another one's role
/// changes nothing.
#[test]
fn the_page_closes_with_the_role() {
    let mut harness = page(AdminTab::Members);
    harness.intent(open_card(BOB));
    harness.message(A, role(BOB, Role::Admin));
    assert!(panel(&harness).card.is_some());
    assert_eq!(harness.model.chat_shown(&harness.states), None);
    harness.message(A, role(ME, Role::Member));
    assert!(harness.view().modal.is_none());
    // The chat under it is on screen again, and followed at once.
    let shown = harness.model.chat_shown(&harness.states);
    assert!(shown.is_some());
    assert_eq!(harness.model.thread.channel(), shown);
}

/// Kicked or banned: the page closes.
#[test]
fn the_page_closes_when_thrown_out() {
    for reason in [StopReason::Kicked, StopReason::Banned(BanExpiry::Permanent)] {
        let mut harness = page(AdminTab::Channels);
        status(&mut harness, ConnectionStatus::Stopped(reason.clone()));
        let shown = harness.view().modal;
        let page = matches!(shown, Some(crate::app::view::ModalView::Admin(_)));
        assert!(!page, "{reason:?}");
    }
}

/// Away: the page stays and says so, its commands do nothing, what is typed is
/// kept, the tabs still change; back, it answers again.
#[test]
fn the_page_waits_for_its_server() {
    let mut harness = page(AdminTab::Channels);
    assert_eq!(panel(&harness).waiting, None);
    away(&mut harness);
    assert_eq!(panel(&harness).waiting.as_deref(), Some("Reconnexion…"));
    harness.intent(Intent::Edit(Field::NewChannel, "photos".into()));
    let create = || Intent::Admin(AdminIntent::Channels(AdminChannelIntent::CreateChannel));
    let kick = AdminIntent::Members(AdminMemberIntent::Kick(user(BOB)));
    for refused in [
        create(),
        Intent::Submit(Field::NewChannel),
        Intent::Admin(kick),
    ] {
        assert!(harness.intent(refused.clone()).is_empty(), "{refused:?}");
        let view = panel(&harness);
        assert!(view.error.is_none() && view.confirm.is_none());
        assert_eq!(view.channels.new_channel.text, "photos");
    }
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    assert_eq!(panel(&harness).tab, AdminTab::Members);
    back(&mut harness, Role::Admin);
    assert_eq!(panel(&harness).waiting, None);
    assert!(!harness.intent(create()).is_empty());
}

/// Back, the page shows what changed meanwhile and reads its tab again; no
/// longer an admin, it closes.
#[test]
fn the_page_is_up_to_date_after_a_cut() {
    let mut harness = read_tab();
    away(&mut harness);
    let commands = back(&mut harness, Role::Admin);
    figures_asked(&commands);
    let state = &harness.states.servers[&A];
    let mut kept = state.channels().to_vec();
    kept.retain(|info| info.id != channel(SALON));
    let categories = state.categories().to_vec();
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels: kept,
        },
    );
    let view = panel(&harness);
    let shown = rows(&view);
    assert!(!shown.is_empty() && shown.iter().all(|row| row.id != channel(SALON)));

    away(&mut harness);
    back(&mut harness, Role::Member);
    assert!(harness.view().modal.is_none());
}

/// Figures cut by the link, or asked while it is away after a cleanup it cut:
/// no error, they are read again once connected.
#[test]
fn a_reading_that_could_not_leave_is_no_error() {
    let mut harness = read_tab();
    let action = StorageIntent::Refresh;
    for error in [RequestError::Interrupted, RequestError::NotConnected] {
        let number = figures_asked(&harness.intent(storage(action)));
        refuse(&mut harness, StorageAsk::Figures(number), error);
        assert_eq!(panel(&harness).error, None);
    }
}

/// Files chosen in the window of the system while the server is away are not
/// lost: the list of the imports has them.
#[test]
fn files_chosen_before_the_cut_are_imported() {
    let mut harness = page(AdminTab::Gifs);
    away(&mut harness);
    let library = GifIntent::SetLibrary(GifLibraryState::Disabled);
    assert!(harness.intent(Intent::Gifs(library)).is_empty());
    let paths = vec!["/g/chat.gif".into()];
    let commands = harness.intent(Intent::Gifs(GifIntent::Import(paths)));
    assert!(matches!(commands.as_slice(), [Command::PrepareFile(_)]));
    assert_eq!(panel(&harness).gifs.expect("the tab").imports.len(), 1);
}
