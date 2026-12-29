//! The sound of the player (F526), from the page to the settings file: the
//! volume of a video is the person's, given back to the next player and never
//! touched meanwhile.

use disvoice_protocol::{PriorityEvent, PriorityState};

use super::windows::go;
use super::*;
use crate::app::intent::Slider;
use crate::app::model::AudioPlan;
use crate::app::model::share_viewer::ViewerMove;
use crate::app::model::tests::slide;
use crate::audio::MuteState;
use crate::player::PlayerVolume;

fn sound(percent: u8, mute: PlayerMute) -> PlayerSound {
    PlayerSound {
        volume: PlayerVolume::from_level(f32::from(percent) / 100.0),
        mute,
    }
}

/// What the player was told of its sound since the last call.
fn told(rig: &mut Rig) -> Vec<PlayerOrder> {
    let calls = std::mem::take(&mut rig.calls).into_iter();
    let orders = calls.filter_map(|call| match call {
        FakeCall::Ordered(order @ (PlayerOrder::Mute | PlayerOrder::Unmute)) => Some(order),
        FakeCall::Ordered(_) | FakeCall::Placed(_) | FakeCall::Shown(_) => None,
    });
    orders.collect()
}

/// Volumes written in the settings file while `time` goes by, by steps of a
/// quarter of a second.
fn saved(rig: &mut Rig, steps: u32) -> Vec<u16> {
    let mut saved = Vec::new();
    for _ in 0..steps {
        advance(&mut rig.harness, Duration::from_millis(250));
        rig.position += Duration::from_millis(250);
        if rig.harness.model.playback_due_in() != Some(Duration::ZERO) {
            continue;
        }
        let commands = rig.harness.model.playback_tick(&rig.harness.states);
        saved.extend(commands.iter().filter_map(|command| match command {
            Command::SaveAudio(prefs) => Some(prefs.player_volume.percent()),
            _ => None,
        }));
        rig.carry_out(commands);
    }
    saved
}

/// F526, D32: a priority speaker lowers the voices and the music, never the
/// video; nor does the volume of the music.
#[test]
fn nothing_of_disvoice_changes_the_volume_of_a_video() {
    let mut rig = Rig::watching(Role::Member);
    let chosen = rig.sound;
    for state in [PriorityState::Priority, PriorityState::Normal] {
        rig.message(ServerMessage::Priority(
            PriorityEvent::PrioritySpeakerChanged {
                user_id: user(BOB),
                channel_id: channel(SALON),
                state,
            },
        ));
        rig.run(2);
    }
    rig.harness.model.prefs.playback_volume = 10.try_into().unwrap();
    rig.settle();
    rig.run(2);
    assert_eq!(told(&mut rig), []);
    assert_eq!(rig.sound, chosen);
}

/// F526: a muted headset mutes the player, which goes on; it is told once each
/// way, and no volume is made of it.
#[test]
fn a_muted_headset_silences_the_video_alone() {
    let mut rig = Rig::watching(Role::Member);
    rig.sound = Some(sound(62, PlayerMute::Off));
    rig.run(3);
    rig.intent(Intent::ToggleDeafen);
    assert_eq!(rig.harness.model.prefs.audio.mute, MuteState::Deafened);
    rig.run(4);
    assert_eq!(told(&mut rig), [PlayerOrder::Mute]);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    assert_eq!(rig.sound, Some(sound(62, PlayerMute::On)));
    rig.intent(Intent::ToggleDeafen);
    rig.run(4);
    assert_eq!(told(&mut rig), [PlayerOrder::Unmute]);
    assert_eq!(rig.sound, Some(sound(62, PlayerMute::Off)));
    assert_eq!(rig.harness.model.prefs.player_volume.percent(), 62);
}

/// F526: the page loses what it is told before it is ready; a headset muted in
/// the meantime is, from the first sound.
#[test]
fn a_headset_muted_while_it_opens_is_told_before_it_plays() {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.play(7);
    rig.act(PlaybackIntent::Watch);
    rig.intent(Intent::ToggleDeafen);
    let ordered = |rig: &mut Rig| {
        let mut calls = std::mem::take(&mut rig.calls);
        calls.retain(|call| matches!(call, FakeCall::Ordered(_)));
        calls
    };
    assert_eq!(ordered(&mut rig), [], "the page would lose it");
    rig.ready();
    let calls = ordered(&mut rig);
    assert_eq!(calls.first(), Some(&FakeCall::Ordered(PlayerOrder::Mute)));
    assert!(calls.contains(&FakeCall::Ordered(PlayerOrder::Play)));
}

/// F526: the volume chosen in YouTube is given to the next player, in another
/// window or for another video, and written once, a second after the last
/// gesture.
#[test]
fn the_volume_chosen_in_the_player_is_kept() {
    let mut rig = Rig::watching(Role::Member);
    assert_eq!(rig.sound, Some(sound(50, PlayerMute::Off)), "at first");
    assert!(saved(&mut rig, 8).is_empty());
    for percent in [55, 60, 72] {
        rig.sound = Some(sound(percent, PlayerMute::Off));
        assert!(saved(&mut rig, 1).is_empty());
    }
    assert!(saved(&mut rig, 3).is_empty());
    assert_eq!(saved(&mut rig, 8), [72]);
    let music = rig.harness.model.prefs.playback_volume;
    assert_eq!(music.percent(), 50, "that of the music is apart");

    go(&mut rig, ViewerMove::OpenWindow);
    assert_eq!(rig.sound, Some(sound(72, PlayerMute::Off)));
    rig.play(8);
    assert_eq!(rig.sound, Some(sound(72, PlayerMute::Off)));
    assert_eq!(told(&mut rig), []);
}

/// F526: chosen just before the player closes, or before quitting, it is not
/// lost.
#[test]
fn a_volume_just_chosen_outlives_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.sound = Some(sound(20, PlayerMute::Off));
    assert!(saved(&mut rig, 1).is_empty());
    rig.act(PlaybackIntent::Stop);
    assert_eq!(saved(&mut rig, 8), [20]);
    assert_eq!(rig.harness.model.playback_due_in(), None, "no wake-up left");

    let mut rig = Rig::watching(Role::Member);
    rig.sound = Some(sound(20, PlayerMute::Off));
    assert!(saved(&mut rig, 1).is_empty());
    let commands = rig.harness.intent(Intent::Quit);
    let saves = |command: &Command| matches!(command, Command::SaveAudio(prefs) if prefs.player_volume.percent() == 20);
    assert!(commands.iter().any(saves));
}

/// F526, X86: muted in YouTube, the next videos are too; the file knows
/// nothing of it. The headset is not such a choice.
#[test]
fn a_video_muted_in_the_player_mutes_the_next_ones() {
    let mut rig = Rig::watching(Role::Member);
    rig.sound = Some(sound(50, PlayerMute::On));
    assert!(saved(&mut rig, 8).is_empty());
    rig.play(8);
    assert_eq!(rig.sound, Some(sound(50, PlayerMute::On)));
    rig.ready();
    rig.run(3);
    rig.sound = Some(sound(50, PlayerMute::Off));
    rig.run(3);

    rig.intent(Intent::ToggleDeafen);
    rig.run(3);
    rig.play(9);
    assert_eq!(rig.sound, Some(sound(50, PlayerMute::On)));
    rig.ready();
    rig.run(3);
    rig.intent(Intent::ToggleDeafen);
    assert_eq!(rig.sound, Some(sound(50, PlayerMute::Off)));
}

/// F526: the bar of the music sets what the audio chain plays it at, at once,
/// and leaves the video as it is.
#[test]
fn the_volume_of_the_music_goes_to_the_audio_chain_alone() {
    let mut rig = Rig::watching(Role::Member);
    let plan = |rig: &Rig| {
        let plan = rig.harness.model.audio_plan(&rig.harness.states);
        plan.expect("in voice")
    };
    let before = plan(&rig);
    assert_eq!(before.music.percent(), 50, "at first");
    rig.intent(slide(Slider::PlaybackVolume, 200));
    let after = plan(&rig);
    assert_eq!(after.music.percent(), 20);
    let music = before.music;
    assert_eq!(AudioPlan { music, ..after }, before);
    rig.run(2);
    assert_eq!(rig.sound, Some(sound(50, PlayerMute::Off)));
    assert_eq!(told(&mut rig), []);
}
