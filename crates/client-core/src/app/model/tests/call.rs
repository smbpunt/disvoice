//! Dans un serveur, pendant un appel (F180 à F184) : salons et leur
//! nombre de participants, vue d'appel et état sous chaque avatar,
//! membres en ligne, chat d'un salon sans quitter l'appel et retour par
//! le salon vocal.

use disvoice_protocol::{
    ChannelId, Nickname, OnlineUser, Role, SelfVoice, ServerMessage, ServerMute, SpeakingState,
    VoiceJoinReason, VoiceLeaveReason,
};

use super::alerts::share_of;
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message, user};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::panels::{Panel, UserCard};
use crate::app::view::{CallStatus, CallView, CenterView, ChannelItem, ChannelKindView};
use crate::i18n::{Lang, VoiceLabel};
use crate::servers::{ServerEventKind, ServerId, VoiceStatus};

pub(super) const SERVER: ServerId = ServerId(1);

/// Alice connectée, dans le salon vocal où est bob, sur la vue d'appel.
pub(super) fn in_call() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Unmuted,
            self_voice: SelfVoice::Open,
            reason: VoiceJoinReason::Joined,
        },
    );
    harness.event(
        SERVER,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    harness
}

pub(super) fn call(harness: &Harness) -> Option<CallView> {
    match harness.server_view().center {
        CenterView::Call(call) => Some(*call),
        CenterView::Chat(_) | CenterView::NoChannel => None,
    }
}

pub(super) fn chat_channel(harness: &Harness) -> Option<ChannelId> {
    harness.server_view().chat().map(|chat| chat.id)
}

fn status_of(harness: &Harness, name: &str) -> CallStatus {
    call(harness)
        .expect("vue d'appel")
        .participants
        .into_iter()
        .find(|participant| participant.name == name)
        .expect("participant")
        .status
}

/// Salon vocal « salon » dans la colonne des salons.
pub(super) fn salon_item(harness: &Harness) -> ChannelItem {
    harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon")
}

/// Micro et casque de bob, changés de son côté.
fn bob_self_voice(harness: &mut Harness, state: SelfVoice) {
    harness.message(
        SERVER,
        ServerMessage::SelfVoiceChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state,
        },
    );
}

/// Membre `name` en ligne, hors du vocal.
fn online(harness: &mut Harness, id: u64, name: &str) {
    let user = OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(name).unwrap(),
        role: Role::Member,
    };
    harness.message(SERVER, ServerMessage::UserConnected { user });
}

pub(super) fn marks_read(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::MarkRead { .. }))
}

/// F181 : le salon vocal où l'on est montre son nom, le nombre de
/// participants et leurs avatars, sans chat.
#[test]
fn the_joined_voice_channel_shows_the_call() {
    let harness = in_call();
    let call = call(&harness).expect("vue d'appel");
    assert_eq!(call.channel, channel(SALON));
    assert_eq!(call.title, "salon");
    assert_eq!(call.count, "2");
    let names: Vec<&str> = call.participants.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["alice", "bob"]);
    assert_eq!(chat_channel(&harness), None);
}

/// F181 : un seul état sous chaque nom, mis à jour en direct ; « Vous »
/// pour moi, « Écoute » sinon ; parole, partage, micro et casque coupés,
/// coupure par un admin passent devant, dans cet ordre.
#[test]
fn each_avatar_shows_one_live_status() {
    let mut harness = in_call();
    assert_eq!(status_of(&harness, "alice"), CallStatus::You);
    assert_eq!(status_of(&harness, "bob"), CallStatus::Listening);
    harness.message(
        SERVER,
        ServerMessage::SpeakingChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state: SpeakingState::Speaking,
        },
    );
    assert_eq!(status_of(&harness, "bob"), CallStatus::Speaking);
    let share = share_of(BOB, SALON);
    harness.message(SERVER, ServerMessage::ShareStarted { share });
    assert_eq!(status_of(&harness, "bob"), CallStatus::Sharing);
    bob_self_voice(&mut harness, SelfVoice::Muted);
    assert_eq!(status_of(&harness, "bob"), CallStatus::Muted);
    bob_self_voice(&mut harness, SelfVoice::Deafened);
    assert_eq!(status_of(&harness, "bob"), CallStatus::Deafened);
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(BOB),
            state: ServerMute::Muted,
        },
    );
    assert_eq!(status_of(&harness, "bob"), CallStatus::AdminMuted);
}

/// F184 : un salon textuel ouvre son chat sans quitter l'appel, réduit à
/// sa barre ; un clic sur le salon vocal ramène la vue d'appel sans le
/// rejoindre une seconde fois.
#[test]
fn a_text_chat_keeps_the_call_and_the_voice_channel_brings_it_back() {
    let mut harness = in_call();
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::LeaveVoice)),
        "{commands:?}"
    );
    assert_eq!(harness.states.voice, Some((SERVER, channel(SALON))));
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    let place = harness.view().call.expect("barre d'appel").place;
    assert_eq!(place.as_deref(), Some("salon / Les Veilleurs"));

    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::JoinVoice { .. })),
        "{commands:?}"
    );
    assert!(call(&harness).is_some());
    assert_eq!(harness.view().call.expect("barre d'appel").place, None);
}

/// F184 : le chat du salon vocal s'ouvre par le bouton de la vue d'appel
/// (`SelectChannel` du salon) ; il est lu à ce moment-là, pas avant : la
/// vue d'appel cache son chat.
#[test]
fn the_voice_chat_opens_from_the_call_and_is_read_only_then() {
    let mut harness = in_call();
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(40, SALON, BOB),
        },
    );
    assert!(!marks_read(&commands), "{commands:?}");
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));

    let commands = harness.intent(Intent::SelectChannel(channel(SALON)));
    assert!(marks_read(&commands), "{commands:?}");
    assert_eq!(chat_channel(&harness), Some(channel(SALON)));
    assert_eq!(salon_item(&harness).unread, None);
    assert_eq!(harness.states.voice, Some((SERVER, channel(SALON))));
    // Hors de la vue d'appel, la barre d'appel y ramène (F166).
    assert!(harness.view().call.expect("barre").place.is_some());
    harness.intent(Intent::OpenCall);
    assert!(call(&harness).is_some());
}

/// F183 : les membres en ligne, par pseudo, avec « En vocal · {salon} »
/// pour ceux qui y sont ; aucun membre hors ligne n'est inventé.
#[test]
fn online_members_say_where_they_talk() {
    let mut harness = in_call();
    let members = harness.server_view().members;
    assert_eq!(members.title, "En ligne · 2");
    let rows: Vec<(&str, Option<&str>)> = members
        .members
        .iter()
        .map(|member| (member.name.as_str(), member.activity.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("alice", Some("En vocal · salon")),
            ("bob", Some("En vocal · salon"))
        ]
    );
    harness.intent(Intent::LeaveVoice);
    harness.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(ME),
            channel_id: channel(SALON),
            reason: VoiceLeaveReason::Left,
        },
    );
    let members = harness.server_view().members;
    assert_eq!(members.members.len(), 2, "seulement les connectés");
    assert_eq!(members.members[0].activity, None);
}

/// F180 : en-tête du serveur, catégories du serveur gardées, nombre de
/// participants de chaque salon vocal, et « En vocal · {salon} » sous mon
/// pseudo.
#[test]
fn the_channel_panel_keeps_categories_and_counts_voice() {
    let harness = in_call();
    let server = harness.server_view();
    assert_eq!(server.online, "2 en ligne");
    assert_eq!(server.monogram.initials, "LV");
    let groups: Vec<Option<&str>> = server.groups.iter().map(|g| g.name.as_deref()).collect();
    assert_eq!(groups, [None, Some("Jeux"), Some("Vide")]);
    for item in server.groups.iter().flat_map(|group| &group.channels) {
        let expected = (item.kind == ChannelKindView::Voice).then(|| "2".to_owned());
        assert_eq!(item.count, expected, "{}", item.name);
    }
    assert_eq!(server.my_voice.as_deref(), Some("En vocal · salon"));
}

/// Refusé si : le menu du serveur (F65) et la fiche d'un participant
/// (F24) restent atteignables depuis la vue d'appel.
#[test]
fn the_server_menu_and_user_card_stay_reachable_from_the_call() {
    let mut harness = in_call();
    harness.intent(Intent::ToggleServerMenu);
    assert!(harness.server_view().menu.is_some());
    assert!(call(&harness).is_some());
    harness.intent(Intent::ToggleServerMenu);
    harness.intent(Intent::OpenUser(user(BOB)));
    assert_eq!(
        harness.model.panel,
        Some(Panel::User(UserCard {
            server: SERVER,
            user: user(BOB),
        }))
    );
}

/// F184 : revenir d'ailleurs sur le serveur garde ce qu'on regardait ; le
/// salon vocal rejoint depuis l'accueil s'ouvre en vue d'appel.
#[test]
fn the_pane_is_kept_per_server() {
    let mut harness = in_call();
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::SelectServer(SERVER));
    assert!(call(&harness).is_some());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::JoinFromHome(SERVER, channel(SALON)));
    assert!(call(&harness).is_some());
}

/// F181 : « Partage son écran » sous l'avatar de qui partage dans le
/// salon, d'après les partages annoncés par le serveur.
#[test]
fn a_sharer_is_sharing_their_screen() {
    let mut harness = in_call();
    let share = share_of(BOB, SALON);
    harness.message(SERVER, ServerMessage::ShareStarted { share });
    let status = status_of(&harness, "bob");
    assert_eq!(status, CallStatus::Sharing);
    assert_eq!(
        VoiceLabel::Status(status).text(Lang::Fr),
        "Partage son écran"
    );
    assert_eq!(status_of(&harness, "alice"), CallStatus::You);
}

/// F183 : membres triés par pseudo, majuscules ignorées, quel que soit
/// l'ordre d'arrivée ; F24 : un clic sur un membre hors du vocal ouvre
/// sa fiche.
#[test]
fn members_are_sorted_and_open_their_card() {
    let mut harness = in_call();
    online(&mut harness, 5, "Zed");
    online(&mut harness, 3, "Carl");
    online(&mut harness, 4, "Bea");
    let members = harness.server_view().members;
    assert_eq!(members.title, "En ligne · 5");
    let names: Vec<&str> = members.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["alice", "Bea", "bob", "Carl", "Zed"]);
    assert_eq!(members.members[3].activity, None);
    harness.intent(Intent::OpenUser(user(3)));
    assert_eq!(
        harness.model.panel,
        Some(Panel::User(UserCard {
            server: SERVER,
            user: user(3),
        }))
    );
}

/// F180 : un salon vocal vide n'affiche aucun nombre, pas « 0 ».
#[test]
fn an_empty_voice_channel_shows_no_count() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    assert_eq!(salon_item(&harness).count.as_deref(), Some("1"));
    harness.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: VoiceLeaveReason::Left,
        },
    );
    assert_eq!(salon_item(&harness).count, None);
}

/// F180 : hors appel, micro et casque sont en bas des salons, et y
/// basculent.
#[test]
fn out_of_call_mic_and_headset_are_in_the_channel_panel() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    assert!(harness.server_view().mute_in_panel);
    assert_eq!(harness.view().call, None);
    harness.intent(Intent::ToggleMic);
    assert!(harness.view().controls.mic_muted);
    harness.intent(Intent::ToggleDeafen);
    assert!(harness.view().controls.deafened);
    assert!(harness.server_view().mute_in_panel);
}

/// F180, F182 : en appel, micro et casque quittent le panneau des salons
/// pour la barre d'appel, sur la vue d'appel comme dans un chat ; ils y
/// reviennent après le vocal.
#[test]
fn in_call_mic_and_headset_move_to_the_call_bar() {
    let mut harness = in_call();
    assert!(!harness.server_view().mute_in_panel);
    assert!(harness.view().call.is_some());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(!harness.server_view().mute_in_panel);
    // Sur un autre serveur que celui du vocal, la barre d'appel reste.
    harness.connect_in_background(2, "Ailleurs", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.server_view().name, "Ailleurs");
    assert!(!harness.server_view().mute_in_panel);
    harness.intent(Intent::SelectServer(SERVER));
    harness.intent(Intent::LeaveVoice);
    harness.event(SERVER, ServerEventKind::Voice(VoiceStatus::Left));
    assert!(harness.server_view().mute_in_panel);
}
