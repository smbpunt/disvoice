//! Partage regardé dans la vue d'appel (F185), sans réseau : il prend la
//! place des avatars, qui passent en petit au-dessus ; hors de la vue
//! d'appel (chat, accueil), il continue et la barre d'appel le dit ; sa
//! fin, celle du partageur, le vocal quitté ou un déplacement rendent les
//! avatars ; une popup couvre l'image ; deux partages dans le salon.

use disvoice_protocol::{
    ChannelAudience, ClientMessage, ServerMessage, ShareStopReason, VoiceJoinReason,
    VoiceLeaveReason,
};

use super::alerts::{JEUX, voice_joined, voice_left, with_voice_channel};
use super::call::{call, chat_channel};
use super::share::{A, share_commands, share_request};
use super::share_watch::{CAROLE, two_shares, watch};
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, ShareCommand};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::view::{CallBarView, ShareStage};
use crate::servers::{ServerEventKind, VoiceStatus};

/// Ce qui prend la place des avatars, la vue d'appel étant affichée.
fn stage(harness: &Harness) -> Option<ShareStage> {
    call(harness)
        .expect("vue d'appel")
        .share
        .map(|share| share.stage)
}

fn call_bar(harness: &Harness) -> CallBarView {
    harness.view().call.expect("barre d'appel")
}

/// Le partage regardé est toujours celui de `sharer`, et rien n'a été
/// fait pour l'arrêter.
fn still_watching(harness: &Harness, commands: &[Command], sharer: u64) {
    let viewer = harness.view().share.viewer.expect("toujours regardé");
    assert_eq!(viewer.sharer, user(sharer));
    assert!(share_commands(commands).is_empty(), "{commands:?}");
    assert_eq!(share_request(commands), None);
}

/// Rien de regardé : les avatars reviennent en grand.
fn avatars_back(harness: &Harness) {
    assert!(harness.view().share.viewer.is_none());
    assert!(!harness.view().share_in_call());
    if let Some(call) = call(harness) {
        assert_eq!(call.share, None);
    }
}

/// F185 : « Regarder » place le partage au centre, à la place des
/// avatars ; les participants restent, en petit, avec les commandes du
/// partage (F123, F154) ; la colonne des membres reste.
#[test]
fn watching_puts_the_share_in_place_of_the_avatars() {
    let mut harness = two_shares();
    assert_eq!(stage(&harness), None);
    let members = harness.server_view().members;
    watch(&mut harness, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    let view = harness.view();
    assert!(view.share_in_call());
    let names: Vec<_> = call(&harness)
        .expect("vue d'appel")
        .participants
        .into_iter()
        .map(|participant| participant.name)
        .collect();
    assert_eq!(names, ["bob"]);
    let viewer = view.share.viewer.expect("partage regardé");
    assert!(viewer.window_button);
    assert_eq!(viewer.volume.label, "Volume du partage");
    assert_eq!(harness.server_view().members, members);
    // Sur la vue d'appel, la barre d'appel n'en dit rien.
    assert_eq!(call_bar(&harness).watching, None);
}

/// F185 : regarder depuis le chat du salon vocal ramène la vue d'appel,
/// avec le partage au centre.
#[test]
fn watching_from_the_voice_chat_shows_the_call_view() {
    let mut harness = two_shares();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(call(&harness), None);
    watch(&mut harness, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// F185 : ouvrir un chat ne coupe pas le partage ; hors de la vue
/// d'appel, la barre d'appel dit qu'il est regardé ; la barre d'appel
/// ramène la vue d'appel, partage au centre.
#[test]
fn opening_a_chat_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    still_watching(&harness, &commands, BOB);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    assert!(!harness.view().share_in_call());
    let bar = call_bar(&harness);
    assert!(bar.place.is_some());
    assert_eq!(
        bar.watching.as_deref(),
        Some("Vous regardez le partage de bob")
    );
    let commands = harness.intent(Intent::OpenCall);
    still_watching(&harness, &commands, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert_eq!(call_bar(&harness).watching, None);
}

/// Regardé dans sa fenêtre à part, hors de la vue d'appel : le rappel de
/// la fenêtre suffit, la barre d'appel n'en dit rien.
#[test]
fn the_call_bar_leaves_a_share_in_its_window_to_the_reminder() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Share(ShareIntent::OpenWindow));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(call_bar(&harness).watching, None);
    let viewer = harness.view().share.viewer.expect("regardé");
    assert!(viewer.reminder.is_some());
}

/// F185 : regarder, ouvrir le chat du salon vocal par le bouton de la
/// vue d'appel, puis revenir par le salon vocal : le partage est
/// toujours au centre.
#[test]
fn the_voice_chat_then_back_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::SelectChannel(channel(SALON)));
    still_watching(&harness, &commands, BOB);
    assert_eq!(chat_channel(&harness), Some(channel(SALON)));
    assert!(call_bar(&harness).watching.is_some());
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    still_watching(&harness, &commands, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// Sur l'accueil, le partage continue, sans image, et la barre d'appel
/// le dit.
#[test]
fn the_home_screen_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::OpenHome);
    still_watching(&harness, &commands, BOB);
    assert!(!harness.view().share_in_call());
    assert!(call_bar(&harness).watching.is_some());
}

/// F185 : la fin du partage rend les avatars en grand.
#[test]
fn the_share_ending_gives_the_avatars_back() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    avatars_back(&harness);
    assert!(call(&harness).is_some());
}

/// Le partageur quitte le vocal : le serveur arrête son partage, les
/// avatars reviennent.
#[test]
fn the_sharer_leaving_gives_the_avatars_back() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::LeftVoice,
    };
    harness.message(A, stopped);
    harness.message(A, voice_left(BOB, SALON, VoiceLeaveReason::Left));
    avatars_back(&harness);
    let names: Vec<_> = call(&harness)
        .expect("vue d'appel")
        .participants
        .into_iter()
        .map(|participant| participant.name)
        .collect();
    assert!(!names.contains(&"bob".to_owned()), "{names:?}");
}

/// Quitter le vocal pendant qu'on regarde : plus rien de regardé, le
/// serveur revient au chat du salon.
#[test]
fn leaving_voice_while_watching_ends_it() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::LeaveVoice);
    let commands = harness.event(A, ServerEventKind::Voice(VoiceStatus::Left));
    assert!(share_commands(&commands).contains(&ShareCommand::Close));
    avatars_back(&harness);
    assert_eq!(call(&harness), None);
    assert!(harness.view().call.is_none());
}

/// Déplacé par un admin pendant qu'on regarde : le partage de l'ancien
/// salon s'arrête, la vue d'appel montre le nouveau salon, avatars en
/// grand.
#[test]
fn a_move_by_an_admin_ends_the_share() {
    let mut harness = two_shares();
    with_voice_channel(&mut harness, ChannelAudience::default());
    watch(&mut harness, BOB);
    harness.states.voice = Some((A, channel(JEUX)));
    let moved = ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    };
    let mut commands = harness.message(A, moved);
    let joining = VoiceStatus::Joining(channel(JEUX));
    commands.extend(harness.event(A, ServerEventKind::Voice(joining)));
    commands.extend(harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Moved)));
    commands.extend(harness.message(A, voice_joined(ME, JEUX, VoiceJoinReason::Moved)));
    let linked = VoiceStatus::Connected(channel(JEUX));
    commands.extend(harness.event(A, ServerEventKind::Voice(linked)));
    assert!(share_commands(&commands).contains(&ShareCommand::Close));
    avatars_back(&harness);
    let shown = call(&harness).expect("vue d'appel");
    assert_eq!((shown.channel, shown.share), (channel(JEUX), None));
    assert_eq!(call_bar(&harness).watching, None);
}

/// Deux partages dans le salon : regarder l'autre le remplace au centre,
/// sans quitter la vue d'appel.
#[test]
fn another_share_replaces_the_first_in_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    watch(&mut harness, CAROLE);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    let viewer = harness.view().share.viewer.expect("regardé");
    assert_eq!(viewer.sharer, user(CAROLE));
    assert_eq!(viewer.title, "Écran de #3");
}

/// Une popup (fiche d'un participant) couvre l'image : la place reste
/// vide, le partage continue ; elle fermée, l'image revient.
#[test]
fn a_popup_covers_the_picture() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::OpenUser(user(BOB)));
    still_watching(&harness, &commands, BOB);
    assert!(harness.view().modal.is_some());
    assert_eq!(stage(&harness), Some(ShareStage::Covered));
    assert!(!harness.view().share_in_call());
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert!(harness.view().share_in_call());
}

/// « Ne plus regarder » depuis la vue d'appel : les avatars reviennent,
/// le serveur est prévenu.
#[test]
fn stopping_watching_from_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::Share(ShareIntent::StopWatching));
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    assert!(matches!(
        share_request(&commands),
        Some((ClientMessage::UnwatchShare, _))
    ));
    avatars_back(&harness);
    assert!(call(&harness).is_some());
}
