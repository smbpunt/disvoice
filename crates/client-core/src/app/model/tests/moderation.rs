//! Modération vocale côté interface : menu d'un participant pour un admin
//! seulement (F108, F110, F111), coupure visible de tous et subie par la
//! cible (F109), droit de partager d'un canal (F119).

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelInfo, ChannelKind, ChannelName, ClientMessage, Position, Role,
    ServerMessage, ServerMute, SharePolicy,
};

use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Intent, Moderation};
use crate::app::view::{ModalView, ModerationView, UserCardView};
use crate::audio::{AdminMute, MuteState};
use crate::i18n::AdminAction;
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);
/// Second canal vocal, ajouté par [`with_second_voice_channel`].
const JEUX: u64 = 9;

fn card(harness: &Harness) -> UserCardView {
    match harness.view().modal {
        Some(ModalView::User(card)) => card,
        other => panic!("fiche attendue, reçu {other:?}"),
    }
}

fn moderation_menu(harness: &Harness) -> Option<ModerationView> {
    card(harness).moderation
}

fn request(commands: &[Command]) -> Option<(&ClientMessage, &Purpose)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message, purpose, ..
        } => Some((message, purpose)),
        _ => None,
    })
}

/// Ajoute le canal vocal « jeux » à la disposition du serveur.
fn with_second_voice_channel(harness: &mut Harness) {
    let state = harness.states.servers.get(&SERVER).expect("serveur");
    let categories: Vec<CategoryInfo> = state.categories().to_vec();
    let mut channels: Vec<ChannelInfo> = state.channels().to_vec();
    channels.push(ChannelInfo {
        id: channel(JEUX),
        category_id: None,
        name: ChannelName::new("jeux").unwrap(),
        kind: ChannelKind::Voice {
            share: SharePolicy::Everyone,
            bitrate: Bitrate::DEFAULT,
        },
        position: Position(1),
        history: disvoice_protocol::HistoryMode::default(),
        audience: disvoice_protocol::ChannelAudience::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
    });
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
}

/// F108, F110, F111 : un admin voit le menu de bob, qui est en vocal :
/// couper, déplacer vers l'autre canal vocal, sortir. Chaque action part
/// au serveur.
#[test]
fn an_admin_moderates_a_participant_from_his_card() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    with_second_voice_channel(&mut harness);
    harness.intent(Intent::OpenUser(user(BOB)));
    let menu = moderation_menu(&harness).expect("menu de modération pour un admin");
    assert_eq!(menu.mute.label, "Couper son micro");
    let labels: Vec<&str> = menu.moves.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["Déplacer vers « jeux »"]);
    let remove = menu.remove.clone().expect("bob est en vocal");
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
    let commands = harness.intent(remove.intent);
    assert_eq!(
        request(&commands).map(|(message, _)| message),
        Some(&ClientMessage::RemoveFromVoice { user_id: user(BOB) })
    );
    // Une fois coupé, le menu propose de rétablir ; hors du vocal, ni
    // déplacement ni sortie.
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(BOB),
            state: ServerMute::Muted,
        },
    );
    harness.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: disvoice_protocol::VoiceLeaveReason::Left,
        },
    );
    let menu = moderation_menu(&harness).expect("menu");
    assert_eq!(menu.mute.label, "Rétablir son micro");
    assert!(menu.moves.is_empty() && menu.remove.is_none());
    assert!(card(&harness).server_muted);
}

/// Refusé si un membre voit le menu : ni menu, ni requête, même en
/// transmettant l'action ; et personne ne se modère soi-même.
#[test]
fn a_member_sees_no_moderation_menu() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::OpenUser(user(BOB)));
    assert_eq!(moderation_menu(&harness), None);
    let action = Intent::Moderate(Moderation::RemoveFromVoice(user(BOB)));
    assert!(request(&harness.intent(action)).is_none());
    harness.intent(Intent::Cancel);

    let mut admin = Harness::new();
    admin.connect(1, "Un", Role::Admin);
    admin.intent(Intent::OpenUser(user(ME)));
    assert_eq!(moderation_menu(&admin), None);
    let own = Intent::Moderate(Moderation::ServerMute(user(ME), ServerMute::Muted));
    assert!(request(&admin.intent(own)).is_none());
    // L'action ne vaut que pour la fiche ouverte.
    admin.intent(Intent::Cancel);
    admin.intent(Intent::OpenUser(user(BOB)));
    let other = Intent::Moderate(Moderation::RemoveFromVoice(user(ME)));
    assert!(request(&admin.intent(other)).is_none());
}

/// F109 : la coupure se voit sur le participant ; la cible est prévenue,
/// son bouton micro le signale et la porte du micro est fermée par la
/// chaîne audio (F102, F108).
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
            .map(|p| p.admin_mute)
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
        view.notice.as_deref(),
        Some("Un admin de « Un » a coupé votre micro : seul un admin peut le rétablir")
    );
    assert_eq!(plan(&harness), Some(AdminMute::Muted));
    // Le bouton micro est sans effet pendant la coupure : le réglage local
    // ne change pas en douce.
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
        harness.view().notice.as_deref(),
        Some("Un admin de « Un » a rétabli votre micro")
    );
}

/// F110 : la cible d'un déplacement en est prévenue.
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
        harness.view().notice.as_deref(),
        Some("Un admin de « Un » vous a déplacé dans « jeux »")
    );
}

/// F119 : un admin règle le droit de partager d'un canal vocal dans le
/// menu d'administration ; un canal texte n'en a pas.
#[test]
fn an_admin_sets_the_share_right_of_a_voice_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let Some(ModalView::Admin(admin)) = harness.view().modal else {
        panic!("menu d'administration attendu");
    };
    let salon = admin
        .channels
        .iter()
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    let share = salon
        .share
        .clone()
        .expect("droit de partager d'un canal vocal");
    assert_eq!(share.label, "Partage d'écran : tout le monde");
    assert!(!share.highlighted);
    assert!(
        admin
            .channels
            .iter()
            .filter(|item| item.id != channel(SALON))
            .all(|item| item.share.is_none())
    );
    let commands = harness.intent(Intent::Admin(share.action));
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
