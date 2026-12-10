//! Navigation (F164 à F166) et volume des voix de la barre d'appel
//! (F182) : onglets, ouvrir un serveur et en sortir, barre d'appel sur
//! chaque écran en vocal, retour à la vue d'appel.

use disvoice_protocol::{
    Nickname, OnlineUser, Role, SelfVoice, ServerMessage, ServerMute, VoiceJoinReason,
};

use super::{BOB, DISCUSSION, Harness, SALON, channel, slide, user};
use crate::app::intent::{Intent, Slider};
use crate::app::model::Screen;
use crate::app::monogram::Monogram;
use crate::app::view::{AppView, CenterView, MainView, ModalView, NavTab, ServerMenuItem};
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);

/// Deux serveurs connectés ; l'accueil est affiché.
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

/// Canal affiché au centre, en chat ou en vue d'appel.
fn shown_channel(harness: &Harness) -> Option<u64> {
    match harness.server_view().center {
        CenterView::Chat(chat) => Some(chat.id.get()),
        CenterView::Call(call) => Some(call.channel.get()),
        CenterView::NoChannel => None,
    }
}

/// Salon et serveur nommés par la barre d'appel ; `None` sans barre.
fn call_place(harness: &Harness) -> Option<Option<String>> {
    harness.view().call.map(|call| call.place)
}

/// F164 : le client s'ouvre sur l'accueil, avec la barre du haut.
#[test]
fn the_client_opens_on_home() {
    let harness = Harness::new();
    assert_eq!(harness.model.screen, Screen::Home);
    let view = harness.view();
    assert_eq!(view.title_bar.tab(), Some(NavTab::Home));
    assert_eq!(view.main, MainView::Empty);
    assert_eq!(view.call, None);
}

/// F164 : « Accueil » et « Vos serveurs » ; la liste montre tous les
/// serveurs, connectés ou non, et ouvre celui qu'on choisit.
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
    // Sans serveur, « Vos serveurs » reste une liste, vide.
    let mut empty = Harness::new();
    empty.intent(Intent::OpenServers);
    assert!(matches!(empty.view().main, MainView::Servers(_)));
    assert!(empty.view().servers.is_empty());
}

/// F165 : un serveur ouvert est seul à l'écran, sans barre du haut ;
/// « ← Accueil » ramène à l'accueil. Hors ligne, il s'ouvre sur son état
/// de connexion, sans barre du haut non plus.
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
    // Un serveur retiré pendant qu'il est affiché : retour à l'accueil.
    harness.intent(Intent::RemoveServer(B));
    harness.intent(Intent::ConfirmRemoveServer);
    assert_eq!(harness.model.screen, Screen::Home);
}

/// F166 : la barre d'appel est là sur chaque écran tant qu'on est en
/// vocal, réglages exclus, et absente hors vocal. Hors de la vue d'appel,
/// elle nomme le salon et le serveur.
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
    assert_eq!(call_place(&harness), Some(None), "vue d'appel");
    let away = Some(Some("salon / Alpha".to_owned()));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(call_place(&harness), away, "chat d'un salon textuel");
    // Le serveur du vocal se rouvre sur son salon textuel : hors de la vue
    // d'appel aussi.
    for intent in everywhere {
        harness.intent(intent);
        assert_eq!(call_place(&harness), away, "{:?}", harness.model.screen);
    }
    harness.intent(Intent::SelectServer(B));
    assert_eq!(call_place(&harness), away, "autre serveur");
    harness.intent(Intent::OpenSettings);
    assert_eq!(harness.view().call, None, "réglages");
    harness.intent(Intent::Cancel);
    assert_eq!(call_place(&harness), away);
    harness.intent(Intent::LeaveVoice);
    assert_eq!(harness.view().call, None);
}

/// F166 : un clic sur le salon de la barre d'appel ramène au serveur du
/// vocal, sur la vue d'appel de son salon vocal, d'où qu'on vienne, chat
/// du salon vocal compris (F184) ; hors vocal, rien.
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

/// F07, F166 : un seul vocal pour tous les serveurs ; en rejoindre un sur
/// un autre serveur, la barre d'appel le suit, et son clic y ramène.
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

/// Volume des voix donné au moteur pour bob, ou `None` (100 %).
fn bob_volume(harness: &Harness) -> Option<u16> {
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    plan.settings
        .user_volumes
        .get(&user(BOB))
        .map(|volume| volume.percent())
}

/// F182 : le volume des voix multiplie le volume de chacun, borné à
/// 0–100 %, et s'applique à un participant qui arrive ; la barre d'appel montre
/// sa valeur.
#[test]
fn the_voice_volume_scales_every_voice() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(bob_volume(&harness), None);
    let call = harness.view().call.expect("barre d'appel");
    assert_eq!(
        (call.volume.value.as_str(), call.volume.permille),
        ("100 %", 1000)
    );
    assert_eq!(call.volume.slider, Slider::VoiceVolume);

    // Bob est à 150 % sur sa fiche ; les voix à 50 % : 75 %.
    harness.intent(Intent::OpenUser(user(BOB)));
    harness.intent(slide(Slider::UserVolume(user(BOB)), 750));
    harness.intent(Intent::Cancel);
    assert_eq!(bob_volume(&harness), Some(150));
    harness.intent(slide(Slider::VoiceVolume, 500));
    assert_eq!(bob_volume(&harness), Some(75));
    assert_eq!(harness.view().call.expect("barre").volume.value, "50 %");

    // Un participant qui arrive est entendu à 50 %.
    let carol = user(3);
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            server_mute: ServerMute::Unmuted,
            user_id: carol,
            channel_id: channel(SALON),
            self_voice: SelfVoice::Open,
            reason: VoiceJoinReason::Joined,
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&carol].percent(), 50);

    // Bornes : au-delà du bord droit, 100 % ; au-delà du gauche, 0 % ; la
    // même valeur ne s'enregistre pas deux fois.
    harness.intent(slide(Slider::VoiceVolume, 1300));
    assert!(harness.intent(slide(Slider::VoiceVolume, 1000)).is_empty());
    assert_eq!(harness.model.prefs.voice_volume.percent(), 100);
    assert_eq!(bob_volume(&harness), Some(150));
    harness.intent(slide(Slider::VoiceVolume, -50));
    assert_eq!(harness.model.prefs.voice_volume.percent(), 0);
    assert_eq!(bob_volume(&harness), Some(0));
}

/// F182 : le volume des voix se règle aussi sous une fiche ouverte, et
/// il est enregistré avec les réglages audio.
#[test]
fn the_voice_volume_is_saved() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::OpenUser(user(BOB)));
    let commands = harness.click(Slider::VoiceVolume, 300);
    let [crate::app::command::Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu, reçu {commands:?}");
    };
    assert_eq!(prefs.voice_volume.percent(), 30);
}

/// F166 : sous une fenêtre bloquante, le clic sur la barre d'appel ne
/// change pas l'écran, comme les onglets.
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

/// F70, F166 : le serveur du vocal retiré pendant l'appel, la barre
/// d'appel disparaît ; s'il était affiché, l'accueil revient.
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
        assert_eq!(harness.view().call, None, "affiché : {shown}");
        let screen = if shown { Screen::Home } else { Screen::Servers };
        assert_eq!(harness.model.screen, screen);
    }
}

/// F182 : sans état du serveur du vocal (resynchronisation), les volumes
/// réglés restent atténués ; un utilisateur en ligne pas encore annoncé
/// dans le canal l'est déjà, sa voix pouvant précéder son `VoiceJoined`.
#[test]
fn the_voice_volume_holds_without_the_voice_roster() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::OpenUser(user(BOB)));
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
                role: Role::Member,
            },
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&dave].percent(), 50);

    harness.states.servers.remove(&A);
    assert_eq!(bob_volume(&harness), Some(75));
}

/// R2 : mon avatar à droite de la barre du haut, celui du pseudo du
/// bonjour ; ni sans serveur, ni dans un serveur (pas de barre du haut).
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

/// R4 : « Retirer ce serveur » est dans le menu du serveur, pour un membre
/// comme pour un admin, et demande la même confirmation que l'écran hors
/// ligne.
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
