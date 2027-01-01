//! The administration page of someone who is not an admin (F601): the tabs that
//! each right opens, and what becomes of them, and of what is typed, when a
//! right is lost.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, GifLibraryState, ServerRight, UserId};

use super::admin::panel;
use super::admin_channels::rows;
use super::admin_member_lists::{answer_all, asked, members_tab};
use super::storage::A;
use super::{BOB, Harness, SALON, channel, user, welcome};
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminTab, Field, GestureIntent, GifIntent,
    Intent, SelectIntent,
};
use crate::app::member_lists::fake::{Server, banned, gone};
use crate::app::view::ServerMenuItem;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};
use crate::state::ServerState;
use crate::state::role::fixtures::{FRIEND, giving, my_role, told};

use ServerRight::{GiveRoles, ManageChannels, ManageGifs, ManageMembers};

/// On « Alpha », with these rights alone.
fn holder(rights: &[ServerRight]) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.message(A, told(giving(rights, &[FRIEND])));
    harness
}

fn open(harness: &mut Harness) {
    harness.intent(Intent::Admin(AdminIntent::Open));
}

fn show(harness: &mut Harness, tab: AdminTab) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)))
}

fn members(harness: &mut Harness, action: AdminMemberIntent) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::Members(action)))
}

/// What the page asks the server to change, whatever the tab.
fn requests(commands: &[Command]) -> Vec<&ClientMessage> {
    let sent = commands.iter().filter_map(|command| match command {
        Command::Request {
            message,
            purpose: Purpose::Admin(_) | Purpose::Change(_) | Purpose::Gif(_) | Purpose::Rename(..),
            ..
        } => Some(message),
        _ => None,
    });
    sent.collect()
}

/// My rights are now these, on the page of `harness`.
fn left_with(harness: &mut Harness, rights: &[ServerRight]) -> Vec<Command> {
    harness.message(A, told(giving(rights, &[FRIEND])))
}

fn typing_the_name_of(harness: &mut Harness, who: UserId) {
    let target = EditTarget::Nickname(A, who);
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    harness.intent(Intent::Edit(Field::Rename, "Zoé".into()));
    assert!(harness.view().renaming.is_some());
}

fn said(harness: &Harness) -> Option<String> {
    harness.view().notice.map(|notice| notice.text)
}

/// F601: each right alone: « Administration » in the menu, the page on the first
/// of its tabs, and no other one.
#[test]
fn each_right_opens_its_own_tabs() {
    let cases: [(ServerRight, &[AdminTab]); 7] = [
        (ManageChannels, &[AdminTab::Channels]),
        (ManageMembers, &[AdminTab::Members]),
        (GiveRoles, &[AdminTab::Members]),
        (ManageGifs, &[AdminTab::Gifs]),
        (ServerRight::ModerateMessages, &[]),
        (ServerRight::ModerateVoice, &[]),
        (ServerRight::SeeMembers, &[]),
    ];
    for (right, tabs) in cases {
        let mut harness = holder(&[right]);
        assert!(!harness.server_view().admin, "{right:?}");
        harness.intent(Intent::ToggleServerMenu);
        let menu = harness.server_view().menu.expect("the menu");
        let offered = menu.contains(&ServerMenuItem::Administration);
        assert_eq!(offered, !tabs.is_empty(), "{right:?}");
        assert!(menu.contains(&ServerMenuItem::AdminToken));
        assert!(!menu.contains(&ServerMenuItem::ServerPhoto));
        open(&mut harness);
        let Some(first) = tabs.first() else {
            assert!(harness.view().modal.is_none(), "{right:?}");
            continue;
        };
        let shown = panel(&harness);
        assert_eq!((shown.tab, shown.tabs.as_slice()), (*first, tabs));
        for closed in AdminTab::ALL.iter().filter(|tab| !tabs.contains(tab)) {
            show(&mut harness, *closed);
            assert_eq!(panel(&harness).tab, *first, "{right:?}: {closed:?}");
        }
    }
}

/// F601: several rights, the tabs in the order of the column; an admin has
/// them all.
#[test]
fn the_tabs_add_up() {
    let mut harness = holder(&[ManageGifs, GiveRoles, ManageChannels]);
    open(&mut harness);
    let tabs = [AdminTab::Channels, AdminTab::Members, AdminTab::Gifs];
    assert_eq!(panel(&harness).tabs, tabs);
    assert_eq!(panel(&harness).tab, AdminTab::Channels);
    harness.message(A, my_role(Role::Admin));
    assert_eq!(panel(&harness).tabs, AdminTab::ALL);
}

/// F601: « Canaux » has no gear; what would open the settings is refused.
#[test]
fn the_settings_of_a_channel_are_for_the_admins() {
    let settings = AdminChannelIntent::OpenSettings(channel(SALON));
    let settings = Intent::Admin(AdminIntent::Channels(settings));
    let mut harness = holder(&[ManageChannels]);
    open(&mut harness);
    let gears = |harness: &Harness| {
        let view = panel(harness);
        rows(&view).iter().filter(|row| row.gear.is_some()).count()
    };
    assert!(!rows(&panel(&harness)).is_empty());
    assert_eq!(gears(&harness), 0);
    harness.intent(settings.clone());
    assert!(panel(&harness).channels.settings.is_none());
    // An admin who keeps the tab without being one any more loses them.
    harness.message(A, my_role(Role::Admin));
    assert!(gears(&harness) > 0);
    harness.intent(settings);
    let shown = panel(&harness).channels;
    let bitrate = shown.settings.expect("the settings").bitrate;
    harness.intent(bitrate.expect("of a voice channel").opening().unwrap());
    harness.intent(Intent::Select(SelectIntent::Previous));
    left_with(&mut harness, &[ManageChannels]);
    let shown = panel(&harness).channels;
    assert_eq!((shown.settings, shown.settings_hint), (None, None));
    // Its dropdown closed with them: Enter chooses nothing.
    assert_eq!(harness.view().open_select, None);
    let sent = harness.intent(Intent::Select(SelectIntent::Confirm));
    assert_eq!(requests(&sent), [] as [&ClientMessage; 0]);
    assert_eq!(gears(&harness), 0);
}

/// F251, F601: « Gérer les GIF » does not turn the library on or off.
#[test]
fn the_library_is_switched_by_the_admins() {
    let off = || Intent::Gifs(GifIntent::SetLibrary(GifLibraryState::Disabled));
    let mut harness = holder(&[ManageGifs]);
    open(&mut harness);
    assert!(panel(&harness).gifs.expect("the tab").toggle.is_none());
    assert_eq!(requests(&harness.intent(off())), [] as [&ClientMessage; 0]);
    harness.message(A, my_role(Role::Admin));
    assert!(panel(&harness).gifs.expect("the tab").toggle.is_some());
    assert_eq!(requests(&harness.intent(off())).len(), 1);
}

/// F601: the tab is lost while a nickname is typed on it: the first one left
/// opens, the banner says it, and nothing typed is sent; without any left, the
/// page closes.
#[test]
fn a_tab_lost_while_typing() {
    let mut harness = holder(&[ManageMembers, ManageChannels]);
    open(&mut harness);
    show(&mut harness, AdminTab::Members);
    typing_the_name_of(&mut harness, user(BOB));
    let commands = left_with(&mut harness, &[ManageChannels]);
    assert_eq!(requests(&commands), [] as [&ClientMessage; 0]);
    let shown = panel(&harness);
    assert_eq!((shown.tab, shown.tabs.len()), (AdminTab::Channels, 1));
    let expected = "Vous n'avez plus accès à l'onglet « Membres »";
    assert_eq!(said(&harness).as_deref(), Some(expected));
    assert!(harness.view().renaming.is_none());
    let sent = harness.intent(Intent::Submit(Field::Rename));
    assert_eq!(requests(&sent), [] as [&ClientMessage; 0]);

    harness.intent(Intent::Edit(Field::NewChannel, "photos".into()));
    let commands = left_with(&mut harness, &[]);
    assert_eq!(requests(&commands), [] as [&ClientMessage; 0]);
    assert!(harness.view().modal.is_none());
    for late in [
        Intent::Submit(Field::NewChannel),
        Intent::Admin(AdminIntent::Channels(AdminChannelIntent::CreateChannel)),
    ] {
        assert_eq!(requests(&harness.intent(late)), [] as [&ClientMessage; 0]);
    }
}

/// F601: a dropdown open on the tab lost closes with it.
#[test]
fn a_dropdown_leaves_with_its_tab() {
    let mut harness = holder(&[ManageChannels, ManageGifs]);
    open(&mut harness);
    let parent = panel(&harness).channels.new_parent;
    harness.intent(parent.opening().expect("the categories"));
    assert!(harness.view().open_select.is_some());
    left_with(&mut harness, &[ManageGifs]);
    assert_eq!(panel(&harness).tab, AdminTab::Gifs);
    assert_eq!(harness.view().open_select, None);
}

/// F601: a right lost during a cut is seen once connected again.
#[test]
fn a_tab_lost_during_a_cut() {
    let mut harness = holder(&[ManageChannels, ManageGifs]);
    open(&mut harness);
    harness.intent(Intent::Edit(Field::NewChannel, "photos".into()));
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(lost));
    let mut state = ServerState::from_welcome(&welcome("Alpha", Role::Member));
    state.apply(&told(giving(&[ManageGifs], &[])));
    harness.states.servers.insert(A, state);
    harness.event(A, ServerEventKind::Synchronized);
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
    assert_eq!(panel(&harness).tab, AdminTab::Gifs);
    assert!(said(&harness).expect("said").contains("« Canaux »"));
}

/// F585, F601: the tab stays with « Donner des rôles » once « Gérer les
/// membres » is lost: the nickname typed is not sent and the banner says it,
/// the ban being prepared closes, the bans are neither shown nor asked for.
#[test]
fn what_manages_the_members_goes_with_its_right() {
    let server = Server {
        offline: vec![gone(5, 10)],
        bans: vec![banned(7, 3, disvoice_protocol::BanExpiry::Permanent)],
    };
    let mut harness = members_tab(&server);
    let both = left_with(&mut harness, &[ManageMembers, GiveRoles]);
    answer_all(&mut harness, both, &server);
    assert!(panel(&harness).members.banned.is_some());
    members(&mut harness, AdminMemberIntent::StartBan(user(5)));
    assert!(panel(&harness).members.ban().is_some());
    typing_the_name_of(&mut harness, user(BOB));

    let commands = left_with(&mut harness, &[GiveRoles]);
    assert_eq!(requests(&commands), [] as [&ClientMessage; 0]);
    assert!(harness.view().renaming.is_none());
    let expected = "Vous ne pouvez plus changer ce pseudo : rien n'a été enregistré.";
    assert_eq!(said(&harness).as_deref(), Some(expected));
    let shown = panel(&harness);
    assert_eq!(shown.tab, AdminTab::Members);
    assert!(shown.members.ban().is_none() && shown.members.banned.is_none());
    let late = [
        AdminMemberIntent::ConfirmBan,
        AdminMemberIntent::StartBan(user(5)),
        AdminMemberIntent::Kick(user(BOB)),
        AdminMemberIntent::LiftBan(server.bans[0].public_key),
    ];
    for action in late {
        let sent = members(&mut harness, action);
        assert_eq!(requests(&sent), [] as [&ClientMessage; 0]);
    }
    assert!(panel(&harness).members.ban().is_none());

    let mut next = show(&mut harness, AdminTab::Members);
    super::storage::advance(&mut harness, std::time::Duration::from_secs(1));
    next.extend(harness.model.settle_member_lists(&harness.states));
    while let Some((ticket, request)) = asked(&next) {
        let bans = matches!(request, disvoice_protocol::MemberRequest::FetchBans { .. });
        assert!(!bans, "the server would refuse them");
        let answer = disvoice_protocol::ServerMessage::Members(server.reply(&request));
        let asking = crate::app::command::Asked::AdminMembers(ticket);
        let states = &harness.states;
        next = harness.model.reply_arrived(A, (asking, Ok(answer)), states);
    }
    assert!(panel(&harness).members.failed.is_none());
}
