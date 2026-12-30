//! Interface-side voice moderation: voice actions of a card, for an admin
//! only and on a member in voice (F108, F110, F111, F310), cut visible to all and suffered by the
//! target (F109), right to share of a channel (F119).

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelInfo, ChannelKind, ChannelName, ClientMessage, Position, Role,
    ServerMessage, ServerMute, SharePolicy,
};

use super::{BOB, Harness, ME, SALON, channel, open_card, user, welcome};
use crate::app::MemberCardView;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Intent, Moderation};
use crate::app::view::{ModalView, ModerationView};
use crate::audio::{AdminMute, MuteState};
use crate::i18n::AdminAction;
use crate::servers::ServerId;
use crate::state::ServerState;

const SERVER: ServerId = ServerId(1);
/// Second voice channel, added by [`with_second_voice_channel`].
const JEUX: u64 = 9;

fn card(harness: &Harness) -> MemberCardView {
    match harness.view().modal {
        Some(ModalView::MemberCard(card)) => *card,
        other => panic!("card expected, got {other:?}"),
    }
}

fn moderation_menu(harness: &Harness) -> Option<ModerationView> {
    card(harness).voice
}

fn request(commands: &[Command]) -> Option<(&ClientMessage, &Purpose)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message, purpose, ..
        } => Some((message, purpose)),
        _ => None,
    })
}

/// Adds the voice channel "jeux" to the server layout.
fn with_second_voice_channel(harness: &mut Harness) {
    let state = harness.states.servers.get(&SERVER).expect("serveur");
    let categories: Vec<CategoryInfo> = state.categories().to_vec();
    let mut channels: Vec<ChannelInfo> = state.channels().to_vec();
    channels.push(ChannelInfo {
        id: channel(JEUX),
        category_id: None,
        name: ChannelName::new("jeux").unwrap(),
        kind: ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: SharePolicy::Everyone,
            bitrate: Bitrate::DEFAULT,
            webcam: SharePolicy::Everyone,
        },
        position: Position(1),
        history: disvoice_protocol::HistoryMode::default(),
        audience: disvoice_protocol::ChannelAudience::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    });
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
}

/// F108, F109, F110, F111: an admin sees bob's menu, who is in voice:
/// cut, move to the other voice channel, remove. Each action goes
/// to the server. Out of voice, the microphone alone stays offered.
#[test]
fn an_admin_moderates_a_participant_from_his_card() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    with_second_voice_channel(&mut harness);
    harness.intent(open_card(BOB));
    let menu = moderation_menu(&harness).expect("moderation menu for an admin");
    assert_eq!(menu.mute.label, "Couper son micro");
    let labels: Vec<&str> = menu.moves.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["Déplacer vers « jeux »"]);
    let remove = menu.remove.clone();
    let commands = harness.intent(menu.mute.intent.clone());
    assert_eq!(
        request(&commands),
        Some((
            &ClientMessage::ServerMute {
                user_id: user(BOB),
                state: ServerMute::Muted
            },
            &Purpose::Admin(AdminAction::ServerMute)
        ))
    );
    let commands = harness.intent(menu.moves[0].intent.clone());
    assert_eq!(
        request(&commands).map(|(message, _)| message),
        Some(&ClientMessage::MoveVoice {
            user_id: user(BOB),
            channel_id: channel(JEUX)
        })
    );
    let commands = harness.intent(remove.expect("remove").intent);
    assert_eq!(
        request(&commands).map(|(message, _)| message),
        Some(&ClientMessage::RemoveFromVoice { user_id: user(BOB) })
    );
    // Once cut, the menu offers to restore; outside voice, only the
    // microphone (F109, F310).
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(BOB),
            state: ServerMute::Muted,
        },
    );
    let menu = moderation_menu(&harness).expect("menu");
    assert_eq!(menu.mute.label, "Rétablir son micro");
    harness.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: disvoice_protocol::VoiceLeaveReason::Left,
        },
    );
    let menu = moderation_menu(&harness).expect("microphone out of voice");
    assert_eq!(menu.mute.label, "Rétablir son micro");
    assert_eq!((menu.moves.len(), menu.remove), (0, None));
    assert!(card(&harness).server_muted.is_some());
    let restore = harness.intent(menu.mute.intent);
    assert_eq!(
        request(&restore).map(|(message, _)| message),
        Some(&ClientMessage::ServerMute {
            user_id: user(BOB),
            state: ServerMute::Unmuted
        })
    );
    // Out of voice, neither move nor removal leaves.
    let moved = harness.intent(Intent::Moderate(Moderation::Move(user(BOB), channel(JEUX))));
    assert_eq!(request(&moved), None);
    let removed = harness.intent(Intent::Moderate(Moderation::RemoveFromVoice(user(BOB))));
    assert_eq!(request(&removed), None);
    // Offline: no voice action at all.
    harness.message(
        SERVER,
        ServerMessage::UserDisconnected { user_id: user(BOB) },
    );
    assert_eq!(moderation_menu(&harness), None);
}

/// Refused if a member sees the menu: neither menu nor request, even when
/// passing the action; and nobody moderates themselves.
#[test]
fn a_member_sees_no_moderation_menu() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(open_card(BOB));
    assert_eq!(moderation_menu(&harness), None);
    let action = Intent::Moderate(Moderation::RemoveFromVoice(user(BOB)));
    assert!(request(&harness.intent(action)).is_none());
    harness.intent(Intent::Cancel);

    let mut admin = Harness::new();
    admin.connect(1, "Un", Role::Admin);
    admin.intent(open_card(ME));
    assert_eq!(moderation_menu(&admin), None);
    let own = Intent::Moderate(Moderation::ServerMute(user(ME), ServerMute::Muted));
    assert!(request(&admin.intent(own)).is_none());
    // The action only applies to the open card.
    admin.intent(Intent::Cancel);
    admin.intent(open_card(BOB));
    let other = Intent::Moderate(Moderation::RemoveFromVoice(user(ME)));
    assert!(request(&admin.intent(other)).is_none());
}

/// F109: the cut shows on the participant; the target is notified,
/// their microphone button signals it and the microphone gate is closed by the
/// audio chain (F102, F108).
#[test]
fn a_server_mute_is_shown_and_closes_my_microphone() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let muted = |harness: &Harness, nickname: &str| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .flat_map(|channel| channel.participants)
            .find(|participant| participant.name == nickname)
            .map(|participant| participant.server_muted)
    };
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    let plan = |harness: &Harness| {
        harness
            .model
            .audio_plan(&harness.states)
            .and_then(|p| p.admin_mute)
    };
    assert_eq!(plan(&harness), Some(AdminMute::Free));
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(BOB),
            state: ServerMute::Muted,
        },
    );
    assert_eq!(muted(&harness, "bob"), Some(true));
    assert_eq!(harness.view().notice, None);
    assert!(!harness.view().controls.server_muted);
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(ME),
            state: ServerMute::Muted,
        },
    );
    let view = harness.view();
    assert_eq!(muted(&harness, "alice"), Some(true));
    assert!(view.controls.server_muted && view.controls.mic_muted);
    assert_eq!(view.controls.mic_hint, "Micro coupé par un admin");
    assert_eq!(
        view.said(),
        Some("Un admin de « Un » a coupé votre micro : seul un admin peut le rétablir")
    );
    assert_eq!(plan(&harness), Some(AdminMute::Muted));
    // The microphone button has no effect during the cut: the local setting
    // does not change on the sly.
    assert!(harness.intent(Intent::ToggleMic).is_empty());
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
    assert_eq!(plan(&harness), Some(AdminMute::Muted));
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(ME),
            state: ServerMute::Unmuted,
        },
    );
    assert_eq!(plan(&harness), Some(AdminMute::Free));
    assert_eq!(
        harness.view().said(),
        Some("Un admin de « Un » a rétabli votre micro")
    );
}

/// F109, F444, F447: reconnected, the server has not put me back in voice
/// yet and its state says nothing of my cut: it is not taken as lifted.
#[test]
fn a_reconnection_does_not_lift_a_server_mute() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let joined = |server_mute| ServerMessage::VoiceJoined {
        user_id: user(ME),
        channel_id: channel(SALON),
        server_mute,
        self_voice: disvoice_protocol::SelfVoice::Open,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    let told = |harness: &Harness| {
        let plan = harness.model.audio_plan(&harness.states).expect("in voice");
        plan.admin_mute
    };
    assert_eq!(told(&harness), None, "not in voice yet");
    harness.message(SERVER, joined(ServerMute::Muted));
    assert_eq!(told(&harness), Some(AdminMute::Muted));

    let state = ServerState::from_welcome(&welcome("Un", Role::Member));
    harness.states.servers.insert(SERVER, state);
    assert_eq!(told(&harness), None, "reconnected");
    harness.message(SERVER, joined(ServerMute::Muted));
    assert_eq!(told(&harness), Some(AdminMute::Muted));
    harness.message(SERVER, joined(ServerMute::Unmuted));
    assert_eq!(told(&harness), Some(AdminMute::Free));
}

/// F110: the target of a move is notified of it.
#[test]
fn a_moved_user_is_told_where() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    with_second_voice_channel(&mut harness);
    harness.message(
        SERVER,
        ServerMessage::VoiceMoved {
            channel_id: channel(JEUX),
        },
    );
    assert_eq!(
        harness.view().said(),
        Some("Un admin de « Un » vous a déplacé dans « jeux »")
    );
}

/// F119: an admin sets a voice channel's right to share in the
/// administration menu; a text channel has none.
#[test]
fn an_admin_sets_the_share_right_of_a_voice_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let Some(ModalView::Admin(admin)) = harness.view().modal else {
        panic!("administration menu expected");
    };
    let salon = admin
        .channels
        .channels
        .iter()
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    let share = salon
        .share
        .clone()
        .expect("right to share of a voice channel");
    assert_eq!(share.value, "Tout le monde");
    assert!(
        admin
            .channels
            .channels
            .iter()
            .filter(|item| item.id != channel(SALON))
            .all(|item| item.share.is_none())
    );
    let admins = share.options.iter().find(|o| o.label == "Admins seulement");
    let commands = harness.intent(admins.expect("admins").intent.clone().unwrap());
    assert_eq!(
        request(&commands),
        Some((
            &ClientMessage::SetChannelShare {
                channel_id: channel(SALON),
                share: SharePolicy::Admins
            },
            &Purpose::Admin(AdminAction::SharePolicy)
        ))
    );
}
