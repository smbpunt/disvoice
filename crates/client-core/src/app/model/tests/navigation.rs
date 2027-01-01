//! Navigation (F164 to F166) and voices volume of the call bar
//! (F182): tabs, open a server and leave it, call bar on
//! each screen in voice, return to the call view.

use crate::state::Role;
use disvoice_protocol::{
    Nickname, OnlineUser, SelfVoice, ServerMessage, ServerMute, VoiceJoinReason,
};

use super::{BOB, DISCUSSION, Harness, SALON, channel, open_card, slide, user};
use crate::app::intent::{Intent, SettingsTab, Slider};
use crate::app::model::Screen;
use crate::app::monogram::Monogram;
use crate::app::view::{AppView, CenterView, MainView, ModalView, NavTab, ServerMenuItem};
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);

/// Two connected servers; the home is displayed.
fn two_servers_at_home() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.connect(2, "Bravo", Role::Member);
    harness.intent(Intent::OpenHome);
    harness
}

fn shown_server(view: &AppView) -> Option<ServerId> {
    match &view.main {
        MainView::Server(server) => Some(server.id),
        MainView::Offline(offline) => Some(offline.server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) => None,
    }
}

/// Channel displayed in the centre, as chat or call view.
fn shown_channel(harness: &Harness) -> Option<u64> {
    match harness.server_view().center {
        CenterView::Chat(chat) => Some(chat.id.get()),
        CenterView::Call(call) => Some(call.channel.get()),
        CenterView::NoChannel => None,
    }
}

/// Room and server named by the call bar; `None` without a bar.
fn call_place(harness: &Harness) -> Option<Option<String>> {
    harness.view().call.map(|call| call.place)
}

/// F164: the client opens on the home, with the top bar.
#[test]
fn the_client_opens_on_home() {
    let harness = Harness::new();
    assert_eq!(harness.model.screen, Screen::Home);
    let view = harness.view();
    assert_eq!(view.title_bar.tab(), Some(NavTab::Home));
    assert_eq!(view.main, MainView::Empty);
    assert_eq!(view.call, None);
}

/// F164: "Home" and "Your servers"; the list shows all the
/// servers, connected or not, and opens the chosen one.
#[test]
fn each_tab_shows_its_screen() {
    let mut harness = two_servers_at_home();
    assert!(matches!(harness.view().main, MainView::Home(_)));
    assert_eq!(harness.view().title_bar.tab(), Some(NavTab::Home));
    assert!(harness.intent(Intent::OpenServers).is_empty());
    let view = harness.view();
    assert_eq!(view.title_bar.tab(), Some(NavTab::Servers));
    assert!(matches!(view.main, MainView::Servers(_)));
    let names: Vec<_> = view.servers.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Bravo"]);
    assert_eq!(harness.model.selected(), None);
    harness.intent(Intent::SelectServer(B));
    assert_eq!(harness.server_view().name, "Bravo");
    harness.intent(Intent::OpenServers);
    harness.intent(Intent::OpenHome);
    assert!(matches!(harness.view().main, MainView::Home(_)));
    // Without a server, "Your servers" stays a list, empty.
    let mut empty = Harness::new();
    empty.intent(Intent::OpenServers);
    assert!(matches!(empty.view().main, MainView::Servers(_)));
    assert!(empty.view().servers.is_empty());
}

/// F165: an opened server is alone on screen, without the top bar;
/// the house goes back to the home. Offline, it opens on its connection
/// state, without the top bar either.
#[test]
fn a_server_is_opened_then_left() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::OpenServers);
    harness.intent(Intent::SelectServer(A));
    let view = harness.view();
    assert_eq!((shown_server(&view), view.title_bar.tab()), (Some(A), None));
    assert_eq!(harness.model.screen, Screen::Server(A));
    harness.intent(Intent::OpenHome);
    let view = harness.view();
    assert_eq!(
        (shown_server(&view), view.title_bar.tab()),
        (None, Some(NavTab::Home))
    );

    harness.event(
        B,
        ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked)),
    );
    harness.states.servers.remove(&B);
    harness.intent(Intent::SelectServer(B));
    let view = harness.view();
    assert!(matches!(view.main, MainView::Offline(_)), "{:?}", view.main);
    assert_eq!(view.title_bar.tab(), None);
    // A server removed while displayed: back to the home.
    harness.intent(Intent::RemoveServer(B));
    harness.intent(Intent::ConfirmRemoveServer);
    assert_eq!(harness.model.screen, Screen::Home);
}

/// F589: Tab reaches the house of a server, offline included, without
/// anything else on the page; not outside a server, nor under the settings.
#[test]
fn the_keyboard_reaches_the_house_of_a_server() {
    let mut harness = two_servers_at_home();
    assert!(!harness.view().tab_moves());
    harness.intent(Intent::SelectServer(A));
    assert!(harness.view().tab_moves() && !harness.view().reached_by_tab());
    harness.intent(Intent::OpenSettings);
    assert!(!harness.view().tab_moves());
    harness.intent(Intent::Cancel);

    harness.event(
        B,
        ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked)),
    );
    harness.states.servers.remove(&B);
    harness.intent(Intent::SelectServer(B));
    assert!(matches!(harness.view().main, MainView::Offline(_)));
    assert!(harness.view().tab_moves());
}

/// F572: Tab reaches the pencils of « Vos serveurs » and the trashes of the
/// « Profil » tab, whatever the page under it.
#[test]
fn the_keyboard_reaches_the_folders_and_my_links() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::OpenServers);
    assert!(harness.view().tab_moves() && !harness.view().tab_stays_in().is_some());
    harness.intent(Intent::OpenSettings);
    assert!(!harness.view().tab_moves());
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Profile));
    assert!(harness.view().tab_moves() && harness.view().tab_stays_in().is_some());
}

/// F166: the call bar is there on every screen as long as one is in
/// voice, settings excluded, and absent outside voice. Outside the call view,
/// it names the room and the server.
#[test]
fn the_call_bar_is_on_every_screen_in_voice() {
    let mut harness = two_servers_at_home();
    let everywhere = [
        Intent::OpenServers,
        Intent::SelectServer(A),
        Intent::OpenHome,
    ];
    for intent in everywhere.clone() {
        harness.intent(intent);
        assert_eq!(harness.view().call, None, "hors vocal");
    }
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(call_place(&harness), Some(None), "call view");
    let away = Some(Some("salon / Alpha".to_owned()));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(call_place(&harness), away, "text room chat");
    // The voice's server reopens on its text room: outside the call
    // view too.
    for intent in everywhere {
        harness.intent(intent);
        assert_eq!(call_place(&harness), away, "{:?}", harness.model.screen);
    }
    harness.intent(Intent::SelectServer(B));
    assert_eq!(call_place(&harness), away, "autre serveur");
    harness.intent(Intent::OpenSettings);
    assert_eq!(harness.view().call, None, "settings");
    harness.intent(Intent::Cancel);
    assert_eq!(call_place(&harness), away);
    harness.intent(Intent::LeaveVoice);
    assert_eq!(harness.view().call, None);
}

/// F166: a click on the call bar's room brings back to the voice's server,
/// on the call view of its voice room, wherever one comes from, voice
/// room chat included (F184); outside voice, nothing.
#[test]
fn the_call_place_returns_to_the_call() {
    let mut harness = two_servers_at_home();
    assert!(harness.intent(Intent::OpenCall).is_empty());
    assert_eq!(harness.model.screen, Screen::Home);
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    for away in [
        Intent::OpenHome,
        Intent::OpenServers,
        Intent::SelectServer(B),
        Intent::SelectChannel(channel(DISCUSSION)),
        Intent::SelectChannel(channel(SALON)),
    ] {
        harness.intent(Intent::SelectServer(A));
        harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
        harness.intent(away.clone());
        harness.intent(Intent::OpenCall);
        assert_eq!(harness.model.screen, Screen::Server(A), "{away:?}");
        assert!(
            matches!(harness.server_view().center, CenterView::Call(_)),
            "{away:?}"
        );
        assert_eq!(shown_channel(&harness), Some(SALON), "{away:?}");
        assert_eq!(call_place(&harness), Some(None), "{away:?}");
    }
}

/// F07, F166: a single voice for all servers; joining one on
/// another server, the call bar follows it, and its click brings back to it.
#[test]
fn the_call_bar_follows_the_one_voice_channel() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::SelectServer(B));
    assert_eq!(call_place(&harness), Some(Some("salon / Alpha".to_owned())));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(harness.states.voice, Some((B, channel(SALON))));
    assert_eq!(call_place(&harness), Some(None));
    harness.intent(Intent::OpenHome);
    assert_eq!(call_place(&harness), Some(Some("salon / Bravo".to_owned())));
    harness.intent(Intent::OpenCall);
    assert_eq!(harness.model.screen, Screen::Server(B));
}

/// Voices volume given to the engine for bob, or `None` (100%).
fn bob_volume(harness: &Harness) -> Option<u16> {
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    plan.settings
        .user_volumes
        .get(&user(BOB))
        .map(|volume| volume.percent())
}

/// F182: the voices volume multiplies each person's volume, bounded to
/// 0–100%, and applies to a participant who arrives; the call bar shows
/// its value.
#[test]
fn the_voice_volume_scales_every_voice() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(bob_volume(&harness), None);
    let call = harness.view().call.expect("call bar");
    assert_eq!(
        (call.volume.value.as_str(), call.volume.permille),
        ("100 %", 1000)
    );
    assert_eq!(call.volume.slider, Slider::VoiceVolume);

    // Bob is at 150% on his card; voices at 50%: 75%.
    harness.intent(open_card(BOB));
    harness.intent(slide(Slider::UserVolume(user(BOB)), 750));
    harness.intent(Intent::Cancel);
    assert_eq!(bob_volume(&harness), Some(150));
    harness.intent(slide(Slider::VoiceVolume, 500));
    assert_eq!(bob_volume(&harness), Some(75));
    assert_eq!(harness.view().call.expect("barre").volume.value, "50 %");

    // A participant who arrives is heard at 50%.
    let carol = user(3);
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            server_mute: ServerMute::Unmuted,
            user_id: carol,
            channel_id: channel(SALON),
            self_voice: SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: VoiceJoinReason::Joined,
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&carol].percent(), 50);

    // Bounds: beyond the right edge, 100%; beyond the left, 0%; the
    // same value is not saved twice.
    harness.intent(slide(Slider::VoiceVolume, 1300));
    assert!(harness.intent(slide(Slider::VoiceVolume, 1000)).is_empty());
    assert_eq!(harness.model.prefs.voice_volume.percent(), 100);
    assert_eq!(bob_volume(&harness), Some(150));
    harness.intent(slide(Slider::VoiceVolume, -50));
    assert_eq!(harness.model.prefs.voice_volume.percent(), 0);
    assert_eq!(bob_volume(&harness), Some(0));
}

/// F182: the voices volume is also set under an open card, and
/// it is saved with the audio settings.
#[test]
fn the_voice_volume_is_saved() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(open_card(BOB));
    let commands = harness.click(Slider::VoiceVolume, 300);
    let [crate::app::command::Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("saving expected, got {commands:?}");
    };
    assert_eq!(prefs.voice_volume.percent(), 30);
}

/// F166: under a blocking window, the click on the call bar does not
/// change the screen, like the tabs.
#[test]
fn the_call_place_waits_for_a_modal() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::RemoveServer(B));
    assert!(harness.intent(Intent::OpenCall).is_empty());
    assert_eq!(harness.model.screen, Screen::Home);
    assert!(harness.view().modal.is_some());
}

/// F70, F166: the voice's server removed during the call, the call
/// bar disappears; if it was displayed, the home returns.
#[test]
fn removing_the_voice_server_drops_the_call_bar() {
    for shown in [false, true] {
        let mut harness = two_servers_at_home();
        harness.intent(Intent::SelectServer(A));
        harness.intent(Intent::JoinVoice(channel(SALON)));
        if !shown {
            harness.intent(Intent::OpenServers);
        }
        harness.intent(Intent::RemoveServer(A));
        harness.intent(Intent::ConfirmRemoveServer);
        assert_eq!(harness.view().call, None, "displayed: {shown}");
        let screen = if shown { Screen::Home } else { Screen::Servers };
        assert_eq!(harness.model.screen, screen);
    }
}

/// F182: without the voice server's state (resynchronization), the set
/// volumes stay attenuated; an online user not yet announced
/// in the channel already is, their voice possibly preceding their `VoiceJoined`.
#[test]
fn the_voice_volume_holds_without_the_voice_roster() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(open_card(BOB));
    harness.intent(slide(Slider::UserVolume(user(BOB)), 750));
    harness.intent(Intent::Cancel);
    harness.intent(slide(Slider::VoiceVolume, 500));
    let dave = user(4);
    harness.message(
        A,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: dave,
                nickname: Nickname::new("Dave").expect("pseudo"),
                standing: crate::state::role::fixtures::standing(Role::Member),
                status: disvoice_protocol::Status::Online,
                avatar: None,
            },
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&dave].percent(), 50);

    harness.states.servers.remove(&A);
    assert_eq!(bob_volume(&harness), Some(75));
}

/// R2: my avatar on the right of the top bar, that of the greeting's
/// nickname; neither without a server, nor in a server (no top bar).
#[test]
fn the_top_bar_shows_my_avatar() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().me, None);
    let mut harness_with_servers = two_servers_at_home();
    let view = harness_with_servers.view();
    assert_eq!(view.title_bar.tab(), Some(NavTab::Home));
    assert_eq!(view.me, Some(Monogram::of("alice")));
    harness_with_servers.intent(Intent::OpenServers);
    assert_eq!(harness_with_servers.view().me, Some(Monogram::of("alice")));
    harness_with_servers.intent(Intent::SelectServer(A));
    assert_eq!(harness_with_servers.view().me, None);
    harness.intent(Intent::OpenHome);
    assert_eq!(harness.view().me, None);
}

/// R4: "Remove this server" is in the server menu, for a member
/// as for an admin, and asks for the same confirmation as the offline
/// screen.
#[test]
fn the_server_menu_removes_the_server() {
    for role in [Role::Member, Role::Admin] {
        let mut harness = Harness::new();
        harness.connect(1, "Alpha", role);
        harness.intent(Intent::ToggleServerMenu);
        let menu = harness.server_view().menu.expect("menu ouvert");
        assert_eq!(menu.last(), Some(&ServerMenuItem::Remove), "{role:?}");
        let remove = ServerMenuItem::Remove.intent(A);
        assert_eq!(remove, Intent::RemoveServer(A));
        harness.intent(remove);
        assert_eq!(harness.server_view().menu, None);
        assert!(
            matches!(harness.view().modal, Some(ModalView::RemoveServer(_))),
            "{role:?}"
        );
    }
}
