//! Partage regardé dans une fenêtre à part (F154), sans réseau : ouverture,
//! « Ramener », fermeture par le système, plein écran depuis la fenêtre et
//! retour par Échap, autre partage regardé, fin de regard dans chaque cas,
//! place de la fenêtre gardée d'un lancement à l'autre.

use std::time::Duration;

use disvoice_protocol::{ClientMessage, ServerMessage, ShareStopReason};

use super::share::{A, share_commands, share_request};
use super::share_watch::{CAROLE, two_shares, watch};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::{Command, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::ViewerView;
use crate::app::viewer_window::{Screen, ScreenRect, WindowPlacement, viewer_window_placement};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, VoiceStatus};

fn share(intent: ShareIntent) -> Intent {
    Intent::Share(intent)
}

fn viewer(harness: &Harness) -> ViewerView {
    harness.view().share.viewer.expect("partage regardé")
}

fn place(harness: &Harness) -> ViewerPlace {
    viewer(harness).place
}

/// Bob regardé, dans sa fenêtre à part.
fn in_window() -> Harness {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert!(harness.intent(share(ShareIntent::OpenWindow)).is_empty());
    harness
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> ScreenRect {
    ScreenRect::new(x, y, width, height).unwrap()
}

fn placement(screen: &str, bounds: ScreenRect) -> WindowPlacement {
    WindowPlacement {
        screen: screen.to_owned(),
        bounds,
    }
}

/// « Ouvrir dans une fenêtre » : la fenêtre prend le partage, la fenêtre
/// principale perd son panneau et montre le rappel ; rien ne change pour
/// la chaîne de partage.
#[test]
fn opening_the_window_moves_the_share_out_of_the_panel() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert_eq!(place(&harness), ViewerPlace::Panel);
    let commands = harness.intent(share(ShareIntent::OpenWindow));
    assert!(share_commands(&commands).is_empty());
    let shown = viewer(&harness);
    assert_eq!(shown.place, ViewerPlace::Window);
    assert!(shown.place.window_open());
    assert_eq!(shown.window_title, "bob — partage d'écran");
    assert_eq!(
        shown.reminder.as_deref(),
        Some("Partage de bob ouvert dans une fenêtre")
    );
    assert_eq!(shown.window, None);
    assert!(!shown.window_button);
}

/// Le rappel ne vit qu'avec la fenêtre ; il fait partie de la vue du
/// partage, quel que soit l'écran de la fenêtre principale (serveur hors
/// ligne, réglages…).
#[test]
fn the_reminder_follows_the_window_only() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert_eq!(viewer(&harness).reminder, None);
    assert!(viewer(&harness).window_button);
    harness.intent(share(ShareIntent::OpenWindow));
    harness.intent(Intent::OpenSettings);
    assert!(viewer(&harness).reminder.is_some());
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert!(viewer(&harness).reminder.is_some());
    harness.intent(share(ShareIntent::BringBack));
    assert_eq!(viewer(&harness).reminder, None);
}

/// Rien de regardé : pas de fenêtre.
#[test]
fn no_window_without_a_watched_share() {
    let mut harness = two_shares();
    harness.intent(share(ShareIntent::OpenWindow));
    assert!(harness.view().share.viewer.is_none());
    assert_eq!(harness.model.share.viewer, ViewerPlace::Panel);
}

/// « Ramener » : le partage revient dans le panneau, toujours regardé.
#[test]
fn bringing_back_keeps_watching_in_the_panel() {
    let mut harness = in_window();
    let commands = harness.intent(share(ShareIntent::BringBack));
    assert!(share_commands(&commands).is_empty());
    let shown = viewer(&harness);
    assert_eq!((shown.place, shown.sharer), (ViewerPlace::Panel, user(BOB)));
}

/// Fenêtre fermée par le système, même sous une popup de la fenêtre
/// principale : le partage revient dans le panneau, toujours regardé.
#[test]
fn closing_the_window_by_the_system_brings_the_share_back() {
    let mut harness = in_window();
    harness.intent(Intent::RemoveServer(A));
    assert!(harness.view().modal.is_some());
    harness.intent(share(ShareIntent::BringBack));
    let shown = viewer(&harness);
    assert_eq!((shown.place, shown.sharer), (ViewerPlace::Panel, user(BOB)));
    // L'ouverture, elle, part de la fenêtre principale : bloquée.
    harness.intent(share(ShareIntent::OpenWindow));
    assert_eq!(place(&harness), ViewerPlace::Panel);
}

/// « Plein écran » depuis la fenêtre ; Échap (ou la fenêtre plein écran
/// fermée) y revient. La fenêtre reste ouverte derrière.
#[test]
fn fullscreen_from_the_window_returns_to_it() {
    let mut harness = in_window();
    harness.intent(share(ShareIntent::ToggleFullscreen));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Window));
    assert!(full.window_open() && full.fullscreen());
    // Le bouton de la fenêtre sort du plein écran : il le dit.
    assert_eq!(viewer(&harness).fullscreen_button, "Quitter le plein écran");
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(viewer(&harness).fullscreen_button, "Plein écran");
    assert_eq!(place(&harness), ViewerPlace::Window);
    // Le même bouton fait l'aller et le retour.
    harness.intent(share(ShareIntent::ToggleFullscreen));
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Window);
}

/// Depuis le panneau, le plein écran revient au panneau, comme avant.
#[test]
fn fullscreen_from_the_panel_returns_to_the_panel() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert_eq!(
        place(&harness),
        ViewerPlace::Fullscreen(ViewerOrigin::Panel)
    );
    // « Ouvrir dans une fenêtre » n'est pas proposé en plein écran.
    let shown = viewer(&harness);
    assert!(!shown.window_button);
    assert_eq!(shown.fullscreen_button, "Quitter le plein écran");
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Panel);
}

/// Fenêtre fermée pendant le plein écran : Échap mène au panneau.
#[test]
fn a_window_closed_behind_the_fullscreen_leaves_the_panel() {
    let mut harness = in_window();
    harness.intent(share(ShareIntent::ToggleFullscreen));
    harness.intent(share(ShareIntent::BringBack));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Panel));
    assert!(!full.window_open());
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Panel);
}

/// Regarder un autre partage remplace la vidéo dans la fenêtre ouverte,
/// qui reste ouverte, titre et rappel suivant.
#[test]
fn another_share_replaces_the_video_in_the_window() {
    let mut harness = in_window();
    watch(&mut harness, CAROLE);
    let shown = viewer(&harness);
    assert_eq!(
        (shown.place, shown.sharer),
        (ViewerPlace::Window, user(CAROLE))
    );
    assert_eq!(shown.window_title, "#3 — partage d'écran");
    assert_eq!(
        shown.reminder.as_deref(),
        Some("Partage de #3 ouvert dans une fenêtre")
    );
}

/// Fin de regard, fenêtre ouverte (et en plein écran depuis la fenêtre) :
/// plus rien de regardé, la fenêtre se ferme, et un prochain partage
/// regardé s'ouvre dans le panneau.
fn ends_and_closes(end: impl Fn(&mut Harness) -> Vec<Command>) -> Vec<Vec<Command>> {
    let mut all = Vec::new();
    for fullscreen in [false, true] {
        let mut harness = in_window();
        if fullscreen {
            harness.intent(share(ShareIntent::ToggleFullscreen));
        }
        all.push(end(&mut harness));
        assert!(harness.view().share.viewer.is_none());
        assert_eq!(harness.model.share.viewer, ViewerPlace::Panel);
    }
    all
}

/// « Arrêter de regarder », depuis la fenêtre.
#[test]
fn stopping_watching_closes_the_window() {
    for commands in ends_and_closes(|harness| harness.intent(share(ShareIntent::StopWatching))) {
        assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
        let unwatch = (ClientMessage::UnwatchShare, ShareRequest::Unwatch);
        assert_eq!(share_request(&commands), Some(unwatch));
    }
}

/// Le partage regardé s'arrête.
#[test]
fn the_share_ending_closes_the_window() {
    ends_and_closes(|harness| {
        let stopped = ServerMessage::ShareStopped {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: ShareStopReason::Stopped,
        };
        harness.message(A, stopped)
    });
}

/// Sortie du vocal.
#[test]
fn leaving_voice_closes_the_window() {
    ends_and_closes(|harness| {
        harness.intent(Intent::LeaveVoice);
        harness.event(A, ServerEventKind::Voice(VoiceStatus::Left))
    });
}

/// Déconnexion du serveur.
#[test]
fn a_disconnection_closes_the_window() {
    ends_and_closes(|harness| {
        let cut = ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: Duration::from_secs(1),
            cause: RetryCause::Lost,
        };
        harness.event(A, ServerEventKind::Status(cut))
    });
}

/// Après une fin de regard, le partage suivant s'ouvre dans le panneau.
#[test]
fn the_next_share_opens_in_the_panel() {
    let mut harness = in_window();
    harness.intent(share(ShareIntent::StopWatching));
    watch(&mut harness, CAROLE);
    assert_eq!(place(&harness), ViewerPlace::Panel);
}

/// Taille et position : les mouvements sont retenus sans écriture ni
/// nouvel écran ; la dernière place est écrite une fois, à la fermeture
/// de la fenêtre, relue au lancement suivant, et reprise à l'ouverture si
/// l'écran est encore là.
#[test]
fn the_window_place_survives_a_restart() {
    let mut harness = in_window();
    let before = harness.view();
    for x in [2000, 2050, 2100] {
        let moved = placement("second", rect(x, 200, 1280, 720));
        assert!(harness.intent(Intent::PlaceViewerWindow(moved)).is_empty());
    }
    assert_eq!(harness.view(), before);
    let moved = placement("second", rect(2100, 200, 1280, 720));
    let commands = harness.intent(share(ShareIntent::BringBack));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    // Rouverte puis refermée sans bouger : rien à réécrire.
    harness.intent(share(ShareIntent::OpenWindow));
    assert!(harness.intent(share(ShareIntent::BringBack)).is_empty());
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();

    let mut relaunched = two_shares();
    relaunched
        .model
        .loaded(AudioPrefs::load(dir.path()).unwrap(), None, String::new());
    watch(&mut relaunched, BOB);
    relaunched.intent(share(ShareIntent::OpenWindow));
    let saved = viewer(&relaunched).window.expect("place gardée");
    assert_eq!(saved, moved);
    let main = Screen {
        id: "principal".into(),
        bounds: rect(0, 0, 1920, 1080),
    };
    let second = Screen {
        id: "second".into(),
        bounds: rect(1920, 0, 2560, 1440),
    };
    let screens = [main.clone(), second];
    assert_eq!(
        viewer_window_placement(Some(&saved), &main, &screens),
        moved
    );
    // Écran débranché depuis : centre de l'écran principal.
    assert_eq!(
        viewer_window_placement(Some(&saved), &main, std::slice::from_ref(&main)),
        placement("principal", rect(320, 180, 1280, 720))
    );
}

/// Fin de regard fenêtre ouverte : la dernière place est écrite aussi.
#[test]
fn the_window_place_is_kept_when_watching_ends() {
    let mut harness = in_window();
    let moved = placement("principal", rect(10, 10, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(moved.clone()));
    let commands = harness.intent(share(ShareIntent::StopWatching));
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::SaveAudio(_)))
    );
    assert_eq!(harness.model.prefs.viewer_window, Some(moved));
}

/// La fenêtre qui bouge sous une popup est retenue aussi, sans fermer le
/// menu du serveur.
#[test]
fn moving_the_window_passes_any_popup() {
    let mut harness = in_window();
    harness.intent(Intent::ToggleServerMenu);
    let moved = placement("principal", rect(10, 10, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(moved));
    assert_eq!(harness.model.server_menu, Some(A));
    harness.intent(Intent::RemoveServer(A));
    let other = placement("principal", rect(20, 20, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(other.clone()));
    let commands = harness.intent(share(ShareIntent::BringBack));
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(harness.model.prefs.viewer_window, Some(other));
}

/// F154 : la colonne des membres laisse la place au panneau du partage
/// regardé ; le partage parti dans sa fenêtre, elle revient.
#[test]
fn the_members_column_gives_way_to_the_viewer_panel() {
    let mut harness = two_shares();
    assert!(harness.server_view().members.is_some());
    watch(&mut harness, BOB);
    assert!(harness.server_view().members.is_none());
    harness.intent(share(ShareIntent::OpenWindow));
    assert!(harness.server_view().members.is_some());
}
