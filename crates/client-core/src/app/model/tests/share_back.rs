//! Partage qui revient dans la vue d'appel (F154, F185), sans réseau :
//! « Ramener » (rappel, fenêtre à part, fermeture par le système) et la
//! sortie du plein écran parti de la vue d'appel la ramènent à l'écran,
//! d'où que l'on soit, sauf sous une fenêtre bloquante ; un refus du
//! serveur après « Regarder » laisse la vue d'appel avec ses avatars.

use disvoice_protocol::{ErrorCode, Role};

use super::call::{call, chat_channel};
use super::share::{A, share_commands};
use super::share_watch::{two_shares, watch, watch_answer};
use super::{BOB, DISCUSSION, Harness, channel, user};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::share_viewer::ViewerPlace;
use crate::app::view::{MainView, ShareStage};
use crate::servers::{RequestError, ServerId};

fn share(intent: ShareIntent) -> Intent {
    Intent::Share(intent)
}

/// La vue d'appel du serveur A est à l'écran, l'image du partage de Bob
/// au centre.
fn call_view_with_the_picture(harness: &Harness) {
    assert_eq!(harness.model.selected(), Some(A));
    let shown = call(harness).expect("vue d'appel");
    assert_eq!(
        shown.share.map(|share| share.stage),
        Some(ShareStage::Video)
    );
    assert!(harness.view().share_in_call());
    assert_eq!(
        harness.view().share.viewer.expect("regardé").sharer,
        user(BOB)
    );
}

/// Bob regardé dans sa fenêtre à part.
fn in_window() -> Harness {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(share(ShareIntent::OpenWindow));
    harness
}

/// F154, F185 : « Ramener » depuis l'accueil.
#[test]
fn bringing_back_from_home_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::OpenHome);
    assert!(matches!(harness.view().main, MainView::Home(_)));
    harness.intent(share(ShareIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// F154, F185 : « Ramener » depuis un chat du même serveur.
#[test]
fn bringing_back_from_a_chat_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(share(ShareIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// F154, F185 : « Ramener » depuis un autre serveur.
#[test]
fn bringing_back_from_another_server_shows_the_call_view() {
    let mut harness = in_window();
    harness.connect_in_background(2, "Beta", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
    harness.intent(share(ShareIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// Fenêtre à part fermée par le système (même intention que « Ramener »)
/// pendant qu'un chat est affiché : la vue d'appel revient.
#[test]
fn the_system_closing_the_window_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = harness.intent(share(ShareIntent::BringBack));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    call_view_with_the_picture(&harness);
}

/// Sous une fenêtre bloquante, l'écran ne change pas, comme pour « Revenir
/// à l'appel » : le partage revient à sa place, la barre d'appel le dit ;
/// la fenêtre fermée, la barre d'appel ramène la vue d'appel.
#[test]
fn under_a_blocking_window_the_screen_stays() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::RemoveServer(A));
    assert!(!harness.model.accepts(&Intent::OpenCall));
    harness.intent(share(ShareIntent::BringBack));
    assert_eq!(harness.model.share.viewer, ViewerPlace::Call);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(Intent::Cancel);
    let bar = harness.view().call.expect("barre d'appel");
    assert!(bar.watching.is_some());
    harness.intent(Intent::OpenCall);
    call_view_with_the_picture(&harness);
}

/// Échap du plein écran parti de la vue d'appel, la fenêtre principale
/// étant passée sur un chat entre-temps : la vue d'appel revient.
#[test]
fn leaving_the_fullscreen_shows_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(share(ShareIntent::ToggleFullscreen));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(share(ShareIntent::ExitFullscreen));
    call_view_with_the_picture(&harness);
}

/// « Regarder » depuis un chat, puis refus du serveur : la vue d'appel
/// reste, avec ses avatars en grand (pas de place vide) et le bandeau
/// d'erreur.
#[test]
fn a_refused_watch_leaves_the_call_view_with_its_avatars() {
    let mut harness = two_shares();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(share(ShareIntent::Watch(user(BOB))));
    assert!(call(&harness).is_some());
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, BOB, refused);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let shown = call(&harness).expect("vue d'appel");
    assert_eq!(shown.share, None);
    assert!(!shown.participants.is_empty());
    let view = harness.view();
    assert!(view.share.viewer.is_none());
    assert!(!view.share_in_call());
    assert!(view.notice.is_some());
    assert_eq!(view.call.expect("barre d'appel").watching, None);
}
