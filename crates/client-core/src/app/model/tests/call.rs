//! In a server, during a call (F180 to F184): rooms and their
//! participant count, call view and state under each avatar,
//! online members, chat of a room without leaving the call and return through
//! the voice room.

use crate::state::Role;
use disvoice_protocol::{
    ChannelId, Nickname, OnlineUser, SelfVoice, ServerMessage, ServerMute, SpeakingState,
    VoiceJoinReason, VoiceLeaveReason,
};

use super::alerts::share_of;
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message, open_card, user};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::view::{CallStatus, CallView, CenterView, ChannelItem, ChannelKindView};
use crate::i18n::{Lang, VoiceLabel};
use crate::servers::{ServerEventKind, ServerId, VoiceStatus};

pub(super) const SERVER: ServerId = ServerId(1);

/// Alice connected, in the voice room where bob is, on the call view.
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
            speech: disvoice_protocol::SpeechRight::Allowed,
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
        .expect("call view")
        .participants
        .into_iter()
        .find(|participant| participant.name == name)
        .expect("participant")
        .status
}

/// Voice room "salon" in the rooms column.
pub(super) fn salon_item(harness: &Harness) -> ChannelItem {
    harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon")
}

/// Bob's microphone and headset, changed on his side.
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

/// Member `name` online, outside voice.
fn online(harness: &mut Harness, id: u64, name: &str) {
    let user = OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(name).unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    };
    harness.message(SERVER, ServerMessage::UserConnected { user });
}

pub(super) fn marks_read(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::MarkRead { .. }))
}

/// F181: the voice room one is in shows its name, the number of
/// participants and their avatars, without chat.
#[test]
fn the_joined_voice_channel_shows_the_call() {
    let harness = in_call();
    let call = call(&harness).expect("call view");
    assert_eq!(call.channel, channel(SALON));
    assert_eq!(call.title, "salon");
    assert_eq!(call.count, "2");
    let names: Vec<&str> = call.participants.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["alice", "bob"]);
    assert_eq!(chat_channel(&harness), None);
}

/// F181: a single state under each name, updated live; "You"
/// for me, "Listening" otherwise; speech, share, microphone and headset muted,
/// cut by an admin come first, in that order.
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

/// F184: a text room opens its chat without leaving the call, reduced to
/// its bar; a click on the voice room brings back the call view without
/// joining it a second time.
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
    let place = harness.view().call.expect("call bar").place;
    assert_eq!(place.as_deref(), Some("salon / Les Veilleurs"));

    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::JoinVoice { .. })),
        "{commands:?}"
    );
    assert!(call(&harness).is_some());
    assert_eq!(harness.view().call.expect("call bar").place, None);
}

/// F184: the voice room's chat opens through the call view button
/// (`SelectChannel` of the room); it is read at that moment, not before: the
/// call view hides its chat.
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
    // Outside the call view, the call bar brings back to it (F166).
    assert!(harness.view().call.expect("barre").place.is_some());
    harness.intent(Intent::OpenCall);
    assert!(call(&harness).is_some());
}

/// F183: online members, by nickname, with "In voice · {room}"
/// for those in it; no offline member is invented.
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
    assert_eq!(members.members.len(), 2, "only the connected");
    assert_eq!(members.members[0].activity, None);
}

/// F180: server header, server categories kept, number of
/// participants of each voice room, and "In voice · {room}" under my
/// nickname.
#[test]
fn the_channel_panel_keeps_categories_and_counts_voice() {
    let harness = in_call();
    let server = harness.server_view();
    assert_eq!(server.online, "2 en ligne · 12 membres");
    assert_eq!(server.monogram.initials, "LV");
    let groups: Vec<Option<&str>> = server.groups.iter().map(|g| g.name.as_deref()).collect();
    assert_eq!(groups, [None, Some("Jeux"), Some("Vide")]);
    for item in server.groups.iter().flat_map(|group| &group.channels) {
        let expected = (item.kind == ChannelKindView::Voice).then(|| "2".to_owned());
        assert_eq!(item.count, expected, "{}", item.name);
    }
    assert_eq!(server.my_voice.as_deref(), Some("En vocal · salon"));
}

/// Refused if: the server menu (F65) and a participant's card
/// (F24) stay reachable from the call view.
#[test]
fn the_server_menu_and_user_card_stay_reachable_from_the_call() {
    let mut harness = in_call();
    harness.intent(Intent::ToggleServerMenu);
    assert!(harness.server_view().menu.is_some());
    assert!(call(&harness).is_some());
    harness.intent(Intent::ToggleServerMenu);
    harness.intent(open_card(BOB));
    let card = harness.model.card().map(|card| (card.server, card.user));
    assert_eq!(card, Some((SERVER, user(BOB))));
}

/// F184: coming back to the server from elsewhere keeps what one was looking at; the
/// voice room joined from the home opens in call view.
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

/// F181: "Shares their screen" under the avatar of the sharer in the
/// room, from the shares announced by the server.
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

/// F183: members sorted by nickname, capitals ignored, whichever
/// the order of arrival; F24: a click on a member outside voice opens
/// their card.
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
    harness.intent(open_card(3));
    let card = harness.model.card().map(|card| (card.server, card.user));
    assert_eq!(card, Some((SERVER, user(3))));
}

/// F180: an empty voice room shows no number, not "0".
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

/// F180: outside a call, microphone and headset are at the bottom of the rooms, and
/// toggle there.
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

/// F180, F182: in a call, microphone and headset leave the rooms panel
/// for the call bar, on the call view as in a chat; they
/// come back after the voice.
#[test]
fn in_call_mic_and_headset_move_to_the_call_bar() {
    let mut harness = in_call();
    assert!(!harness.server_view().mute_in_panel);
    assert!(harness.view().call.is_some());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(!harness.server_view().mute_in_panel);
    // On a server other than the voice one, the call bar stays.
    harness.connect_in_background(2, "Ailleurs", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.server_view().name, "Ailleurs");
    assert!(!harness.server_view().mute_in_panel);
    harness.intent(Intent::SelectServer(SERVER));
    harness.intent(Intent::LeaveVoice);
    harness.event(SERVER, ServerEventKind::Voice(VoiceStatus::Left));
    assert!(harness.server_view().mute_in_panel);
}
