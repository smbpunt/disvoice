//! The administration as a page (F575, F577, F587): what is behind it, what it
//! says of my voice, a member's card over it, and Tab which stays on it.

use disvoice_protocol::{Role, VoiceJoinReason};

use super::admin_channels::open_settings;
use super::alerts::voice_joined;
use super::storage::{A, panel};
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message, open_card, user};
use crate::app::command::Command;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminTab, AdminTarget, Field, GestureIntent, Intent,
    MemberCardIntent, SettingsTab,
};
use crate::app::interface_prefs::ThemeChoice;
use crate::app::view::on_screen::TabGround;
use crate::app::view::{ModalView, SettingsView};
use crate::servers::ServerId;

fn open() -> Intent {
    Intent::Admin(AdminIntent::Open)
}

/// Admin of "Alpha", the page open.
fn page() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(open());
    harness
}

fn created(harness: &mut Harness, id: u64) -> Vec<Command> {
    let message = message(id, DISCUSSION, BOB);
    harness.message(
        A,
        disvoice_protocol::ServerMessage::MessageCreated { message },
    )
}

/// F575: a message of the channel left behind the page stays unread, until
/// « Retour au serveur » shows it.
#[test]
fn a_message_behind_the_page_stays_unread() {
    let read = |commands: &[Command]| {
        let mut commands = commands.iter();
        commands.any(|command| matches!(command, Command::MarkRead { .. }))
    };
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(read(&created(&mut harness, 40)), "in sight");
    let unread = |harness: &Harness| harness.states.servers[&A].unread(channel(DISCUSSION));
    harness.intent(open());
    assert!(!read(&created(&mut harness, 41)));
    assert_eq!(unread(&harness), 1);
    let commands = harness.intent(Intent::Admin(AdminIntent::Close));
    assert!(harness.view().modal.is_none());
    assert!(read(&commands));
    assert_eq!(unread(&harness), 0);
}

/// F575, F497: the page hides the animated backdrop, which stops.
#[test]
fn the_backdrop_stops_behind_the_page() {
    let mut harness = page();
    harness.intent(Intent::Cancel);
    harness.intent(Intent::SetTheme(ThemeChoice::Neon));
    assert!(harness.view().backdrop_scene(true).moves());
    harness.intent(open());
    assert!(!harness.view().backdrop_scene(true).moves());
}

/// F575: the information banner is seen, and closed, without leaving the page.
#[test]
fn the_banner_closes_on_the_page() {
    let mut harness = page();
    harness.already_said("Fait");
    assert_eq!(harness.view().said(), Some("Fait"));
    harness.close_notice();
    assert_eq!(harness.view().said(), None);
    assert_eq!(panel(&harness).tab, AdminTab::Channels);
}

/// F577, F166: in voice, the page names my channel, with its server when it is
/// another one, in place of the call bar; the microphone and the headset still
/// answer.
#[test]
fn my_voice_is_on_the_page() {
    let mut harness = page();
    assert_eq!(panel(&harness).voice, None);
    harness.intent(Intent::Cancel);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
    assert!(harness.view().call.is_some());
    harness.intent(open());
    assert!(harness.view().call.is_none());
    assert_eq!(panel(&harness).voice.as_deref(), Some("salon"));
    let before = harness.view().controls;
    harness.intent(Intent::ToggleMic);
    assert_ne!(harness.view().controls, before);
    assert_eq!(panel(&harness).tab, AdminTab::Channels);

    harness.intent(Intent::Cancel);
    harness.connect_in_background(2, "Beta", Role::Admin);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(open());
    let place = panel(&harness).voice.expect("still in voice");
    assert!(
        place.contains("salon") && place.contains("Alpha"),
        "{place}"
    );
}

/// F587: the card opens over the page, which stays under it; a click outside
/// or the cross closes the card alone.
#[test]
fn a_card_opens_over_the_page() {
    let mut harness = page();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let row = panel(&harness).members.members.into_iter();
    let bob = row.filter(|row| row.id == user(BOB)).map(|row| row.card);
    let card = Intent::MemberCard(MemberCardIntent::Close);
    for close in [Intent::DismissOutside, card] {
        harness.intent(open_card(BOB));
        let shown = panel(&harness).card.expect("the card");
        assert!(bob.clone().any(|card| card.user == shown.user));
        harness.intent(close);
        assert!(panel(&harness).card.is_none());
        assert_eq!(panel(&harness).tab, AdminTab::Members);
    }
}

/// F587: the nickname is typed on the card; the page keeps its own fields.
#[test]
fn the_card_over_the_page_takes_its_nickname() {
    let mut harness = page();
    harness.intent(open_card(BOB));
    harness.intent(Intent::MemberCard(MemberCardIntent::StartRename));
    let typed = "robert".into();
    harness.intent(Intent::Edit(Field::MemberNickname, typed));
    let text = |harness: &Harness| {
        let card = panel(harness).card.expect("the card");
        card.nickname_field().map(|field| field.text.clone())
    };
    assert_eq!(text(&harness).as_deref(), Some("robert"));
    harness.intent(Intent::DismissOutside);
    assert_eq!(text(&harness).as_deref(), Some("robert"), "being typed");
}

/// X171: "Edit my profile" on my card leaves the page for the settings.
#[test]
fn my_profile_leaves_the_page() {
    let mut harness = page();
    harness.intent(open_card(ME));
    harness.intent(Intent::MemberCard(MemberCardIntent::EditMine));
    let Some(ModalView::Settings(settings)) = harness.view().modal else {
        panic!("settings expected");
    };
    assert!(matches!(*settings, SettingsView::Profile(_)));
    assert_eq!(settings.tab(), SettingsTab::Profile);
}

/// F578: another tab closes what was in progress in the one left, and keeps
/// what is typed.
#[test]
fn another_tab_starts_clean() {
    let mut harness = page();
    harness.intent(Intent::Edit(Field::NewChannel, "photos".into()));
    let target = AdminTarget::Channel(channel(DISCUSSION));
    let edit = GestureIntent::EditName(EditTarget::Place(ServerId(1), target));
    harness.intent(Intent::Gesture(edit));
    open_settings(&mut harness, DISCUSSION);
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::StartBan(user(BOB)),
    )));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    let view = panel(&harness);
    assert!(harness.view().renaming.is_none() && view.members.ban.is_none());
    assert!(view.channels.settings.is_none());
    assert_eq!(view.channels.new_channel.text, "photos");
}

/// F575, F587: Tab walks the page, or the card over it.
#[test]
fn tab_stays_on_the_page() {
    let mut harness = page();
    let ground = |harness: &Harness| {
        let view = harness.view();
        assert_eq!(view.tab_moves(), view.tab_stays_in().is_some());
        view.tab_stays_in()
    };
    assert_eq!(ground(&harness), Some(TabGround::Admin));
    harness.intent(open_card(BOB));
    assert_eq!(ground(&harness), Some(TabGround::AdminCard));
    harness.intent(Intent::Cancel);
    assert_eq!(ground(&harness), Some(TabGround::Admin));
}
