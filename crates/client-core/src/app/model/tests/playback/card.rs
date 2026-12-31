//! The card of the music (F527): what it shows with and without the control, and
//! for each thing that holds the music back (F549, F564).

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    ChannelAudience, PlaybackAction, PlaybackDuration, PlaybackHold, PlaybackMedia,
    PlaybackRequest, PlaybackState, RetryDelay,
};

use super::super::alerts::{JEUX, with_voice_channel};
use super::super::slide;
use super::*;
use crate::app::intent::{CardAnchor, MusicCardIntent, SharedSlider, Slider};
use crate::app::view::{MainView, ModalView, MusicCardView, SideView};

const MUSIC: PlaybackMedia = PlaybackMedia::Music;

/// The click on the music of `room`.
pub(super) fn click(room: u64) -> Intent {
    let anchor = CardAnchor::new(300, 200, 1440, 900);
    Intent::MusicCard(MusicCardIntent::Open(A, channel(room), anchor))
}

pub(super) fn open(rig: &mut Rig) {
    rig.intent(click(SALON));
}

/// The card near the click.
pub(super) fn floating(rig: &Rig) -> Option<MusicCardView> {
    match rig.harness.view().modal {
        Some(ModalView::MusicCard(view)) => Some(view.card),
        Some(other) => panic!("the card of the music expected, got {other:?}"),
        None => None,
    }
}

/// The card in the right column.
pub(super) fn in_column(rig: &Rig) -> Option<MusicCardView> {
    match rig.harness.view().main {
        MainView::Server(server) => match server.side {
            SideView::Music(card) => Some(*card),
            SideView::Members | SideView::Pins(_) | SideView::Search(_) | SideView::Queue(_) => {
                None
            }
        },
        other => panic!("a server expected, got {other:?}"),
    }
}

/// The card, wherever it is.
pub(super) fn card(rig: &Rig) -> MusicCardView {
    floating(rig)
        .or_else(|| in_column(rig))
        .expect("the card of the music")
}

/// Music 7 of `requester`, 200 s long, at 60 s, in `room`.
fn plays(rig: &mut Rig, room: u64, requester: u64, (state, hold): (PlaybackState, Hold)) {
    let mut music = item(7, MUSIC, requester);
    music.entry.duration_ms = PlaybackDuration::new(200_000).ok();
    let mut playback = current_in(room, music, state, 60);
    playback.current.hold = hold;
    rig.told(started(playback));
}

type Hold = Option<PlaybackHold>;

fn refused(ms: u64) -> Hold {
    let retry_in_ms = RetryDelay::new(ms).unwrap();
    Some(PlaybackHold::Refused { retry_in_ms })
}

/// "Pause" or "Reprendre", and whether it can be clicked.
fn toggle(rig: &Rig) -> Option<(String, bool)> {
    let toggle = card(rig).controls?.toggle;
    Some((toggle.label, toggle.intent.is_some()))
}

fn movable(rig: &Rig) -> bool {
    card(rig).progress.expect("a length").movable
}

/// F527: the title, who asked, the time, my volume and "File" for everyone;
/// without the control, no button, and a bar that does not move.
#[test]
fn everyone_reads_the_card_and_who_controls_acts() {
    let playing = (PlaybackState::Playing, None);
    for (role, requester, mine) in [
        (Role::Member, BOB, false),
        (Role::Member, ME, true),
        (Role::Admin, BOB, true),
    ] {
        let mut rig = Rig::new(role);
        plays(&mut rig, SALON, requester, playing);
        open(&mut rig);
        let shown = card(&rig);
        assert_eq!(shown.playing.label, "Musique");
        assert_eq!(shown.playing.title, "Un titre");
        assert_eq!(shown.requester, "Demandé par bob");
        assert_eq!(
            (shown.time.to_string().as_str(), shown.state),
            ("1:00 / 3:20", None)
        );
        let volume = shown.volume.expect("my volume");
        assert_eq!(volume.slider, Slider::PlaybackVolume);
        assert_eq!((volume.label.as_str(), volume.permille), ("Volume", 500));
        assert!(shown.queue.is_some() && shown.close.is_some());
        assert_eq!(movable(&rig), mine, "{role:?} {requester}");
        let expected = mine.then(|| ("Pause".to_owned(), true));
        assert_eq!(toggle(&rig), expected, "{role:?} {requester}");
        let next = shown.controls.map(|controls| controls.next.0);
        assert_eq!(next.as_deref(), mine.then_some("Suivant"));
    }
}

/// F526: the bar of the card sets my volume, and says it.
#[test]
fn the_volume_is_set_on_the_card() {
    let mut rig = Rig::new(Role::Member);
    plays(&mut rig, SALON, BOB, (PlaybackState::Playing, None));
    open(&mut rig);
    rig.intent(slide(Slider::PlaybackVolume, 200));
    let saved = rig
        .harness
        .intent(Intent::ReleaseSlider(Slider::PlaybackVolume));
    let volumes = saved.iter().filter_map(|command| match command {
        Command::SaveAudio(prefs) => Some(prefs.music_volume.percent()),
        _ => None,
    });
    assert_eq!(volumes.collect::<Vec<_>>(), [20]);
    assert_eq!(card(&rig).volume.unwrap().permille, 200);
    assert_eq!(rig.sent, [], "for me alone");
}

/// F527: what it does by itself is said, with the button that goes with it.
#[test]
fn the_card_says_what_the_music_does() {
    let mut rig = Rig::new(Role::Admin);
    for (state, said, button) in [
        (PlaybackState::Loading, Some("Chargement…"), "Pause"),
        (PlaybackState::Playing, None, "Pause"),
        (PlaybackState::Paused, Some("En pause"), "Reprendre"),
    ] {
        plays(&mut rig, SALON, BOB, (state, None));
        open(&mut rig);
        assert_eq!(card(&rig).state.as_deref(), said, "{state:?}");
        assert_eq!(toggle(&rig), Some((button.to_owned(), true)), "{state:?}");
        assert!(movable(&rig), "{state:?}");
    }
}

/// F549, F564: for each thing that holds the music back, why, and "Reprendre",
/// greyed as long as it would do nothing; "Suivant" always goes. Whoever does
/// not control it reads the wait instead.
#[test]
fn the_card_says_what_holds_the_music_back() {
    let refuses = "YouTube refuse les demandes pour le moment.";
    let lost = "Interrompue : le serveur ne reçoit plus la musique.";
    let ready = "Interrompue, prête à reprendre.";
    let wait = format!("{refuses} Reprise possible dans 10:00.");
    let cases = [
        (
            refused(600_000),
            refuses,
            wait.as_str(),
            ("Reprendre dans 10:00", false),
        ),
        (Some(PlaybackHold::Lost), lost, lost, ("Reprendre", false)),
        (Some(PlaybackHold::Ready), ready, ready, ("Reprendre", true)),
    ];
    for (hold, mine, theirs, (label, active)) in cases {
        let mut rig = Rig::new(Role::Member);
        plays(&mut rig, SALON, ME, (PlaybackState::Paused, hold));
        open(&mut rig);
        assert_eq!(card(&rig).state.as_deref(), Some(mine), "{hold:?}");
        assert_eq!(toggle(&rig), Some((label.to_owned(), active)), "{hold:?}");
        assert_eq!(movable(&rig), active, "{hold:?}");
        let next = card(&rig).controls.unwrap().next.1;
        rig.intent(next);
        let skip = PlaybackRequest::ControlPlayback {
            entry_id: entry_id(7),
            action: PlaybackAction::Skip,
        };
        assert_eq!(rig.sent, [skip], "{hold:?}");

        plays(&mut rig, SALON, BOB, (PlaybackState::Paused, hold));
        assert_eq!(card(&rig).state.as_deref(), Some(theirs), "{hold:?}");
        assert_eq!((toggle(&rig), movable(&rig)), (None, false), "{hold:?}");
    }
}

/// F564: the server says the wait once: the card counts it, once a second, to
/// its end, and never plays by itself; "Reprendre" comes with what the server
/// says next.
#[test]
fn the_wait_is_counted_here() {
    let mut rig = Rig::new(Role::Admin);
    plays(
        &mut rig,
        SALON,
        BOB,
        (PlaybackState::Paused, refused(61_500)),
    );
    let due = |rig: &Rig| rig.harness.model.banner_moves_in(&rig.harness.states);
    assert_eq!(due(&rig), None, "no card, nothing to draw");
    open(&mut rig);
    let label = |rig: &Rig| toggle(rig).unwrap().0;
    assert_eq!(label(&rig), "Reprendre dans 1:02");
    advance(&mut rig.harness, Duration::from_millis(400));
    assert_eq!(due(&rig), Some(Duration::from_millis(600)));
    assert_eq!(label(&rig), "Reprendre dans 1:02");
    advance(&mut rig.harness, Duration::from_millis(600));
    assert_eq!(label(&rig), "Reprendre dans 1:01");
    advance(&mut rig.harness, Duration::from_secs(90));
    let over = Some(("Reprendre dans 0:00".to_owned(), false));
    assert_eq!((toggle(&rig), due(&rig)), (over, None));

    let ready = Some(PlaybackHold::Ready);
    plays(&mut rig, SALON, BOB, (PlaybackState::Paused, ready));
    let resume = card(&rig).controls.unwrap().toggle.intent;
    rig.intent(resume.expect("it can be played again"));
    let position_ms = PlaybackPosition::new(60_000).unwrap();
    let resumed = PlaybackRequest::ControlPlayback {
        entry_id: entry_id(7),
        action: PlaybackAction::Resume { position_ms },
    };
    assert_eq!(rig.sent, [resumed]);
}

/// The music held back under the pointer: its bar is let go, nothing is sent.
#[test]
fn a_bar_held_is_let_go_when_the_music_is_held_back() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, SALON, BOB, (PlaybackState::Playing, None));
    open(&mut rig);
    let bar = Slider::Shared(SharedSlider::Position(A, channel(SALON), MUSIC));
    rig.intent(slide(bar, 800));
    assert_eq!(card(&rig).progress.unwrap().slider.permille, 800);
    let lost = Some(PlaybackHold::Lost);
    plays(&mut rig, SALON, BOB, (PlaybackState::Paused, lost));
    assert_eq!(card(&rig).progress.unwrap().slider.permille, 300);
    rig.intent(Intent::ReleaseSlider(bar));
    assert_eq!(rig.sent, []);
}

/// The music of a channel where I am not: read, without the volume of what I do
/// not hear, nor a queue that is not told to me.
#[test]
fn the_card_of_another_channel_is_only_read() {
    let mut rig = Rig::new(Role::Member);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    plays(&mut rig, JEUX, BOB, (PlaybackState::Playing, None));
    rig.intent(click(JEUX));
    let shown = card(&rig);
    assert_eq!(shown.playing.title, "Un titre");
    assert_eq!((shown.volume, shown.queue), (None, None));
}
