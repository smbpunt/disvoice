//! The sound of the player never goes out with my own share.

use disvoice_protocol::{ShareAudio, ShareSource};

use super::super::share::{answered, go_live};
use super::*;
use crate::app::command::ShareCommand;
use crate::app::intent::{LauncherIntent, LauncherTab, ShareIntent};
use crate::app::model::{LauncherEvent, Outgoing};
use crate::media::SharedSound;

/// Orders to the sound of the share, and the opening of a player, in order.
fn steps(commands: &[Command]) -> Vec<&'static str> {
    let steps = commands.iter().filter_map(|command| match command {
        Command::Share(ShareCommand::Sound(SharedSound::Silence)) => Some("silence"),
        Command::Share(ShareCommand::Sound(SharedSound::Captured)) => Some("sound"),
        Command::Player(PlayerCommand::Open(..)) => Some("open"),
        _ => None,
    });
    steps.collect()
}

fn sharing(source: ShareSource) -> Rig {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    go_live(&mut rig.harness, ShareAudio::WithAudio);
    if let Outgoing::Live { shared, .. } = &mut rig.harness.model.share.outgoing {
        shared.source = source;
    }
    rig.play(7);
    rig
}

fn act(rig: &mut Rig, intent: Intent) -> Vec<&'static str> {
    let commands = rig.harness.intent(intent);
    let steps = steps(&commands);
    rig.carry_out(commands);
    steps
}

/// What the engine does when the time the model asked for is over.
fn wait(rig: &mut Rig, time: Duration) -> Vec<&'static str> {
    advance(&mut rig.harness, time);
    let commands = rig.harness.model.playback_tick(&rig.harness.states);
    let steps = steps(&commands);
    rig.carry_out(commands);
    steps
}

fn note(rig: &Rig) -> Option<String> {
    rig.harness.view().share.sending.expect("shared").silent
}

const WATCH: Intent = Intent::Playback(PlaybackIntent::Watch);
const STOP: Intent = Intent::Playback(PlaybackIntent::Stop);

/// Silent before the player opens, so that nothing of it leaves; back once it
/// is closed and its last sounds are gone; and I am told.
#[test]
fn a_shared_screen_is_silent_while_i_watch() {
    let mut rig = sharing(ShareSource::Screen);
    assert_eq!(note(&rig), None);
    assert_eq!(act(&mut rig, WATCH), ["silence", "open"]);
    let said = note(&rig).expect("said");
    assert!(said.contains("tant que vous regardez"), "{said}");
    assert_eq!(act(&mut rig, STOP), [""; 0]);
    let left = rig.harness.model.playback_due_in();
    assert_eq!(left, Some(Duration::from_secs(2)));
    assert_eq!(wait(&mut rig, Duration::from_millis(1900)), [""; 0]);
    assert_eq!(wait(&mut rig, Duration::from_millis(100)), ["sound"]);
    assert_eq!(rig.harness.model.playback_due_in(), None, "no wake-up left");
    assert_eq!(note(&rig), None);
}

/// Off the screen, the player is paused: the viewers hear the rest again; on
/// its return, silence comes first.
#[test]
fn the_sound_comes_back_while_the_player_is_hidden() {
    let mut rig = sharing(ShareSource::Screen);
    act(&mut rig, WATCH);
    rig.ready();
    rig.run(4);
    assert_eq!(act(&mut rig, Intent::OpenSettings), [""; 0]);
    let mut heard = Vec::new();
    for _ in 0..12 {
        heard.extend(wait(&mut rig, Duration::from_millis(250)));
    }
    assert_eq!(heard, ["sound"]);
    let commands = rig.harness.intent(Intent::Cancel);
    let silent = commands.iter().position(|command| {
        matches!(
            command,
            Command::Share(ShareCommand::Sound(SharedSound::Silence))
        )
    });
    let shown = commands.iter().position(|command| {
        let shows = PlayerShown::Shown;
        matches!(command, Command::Player(PlayerCommand::Show(_, shown)) if *shown == shows)
    });
    assert!(silent.expect("silent") < shown.expect("shown"));
}

/// A breakdown closes the player without any other action: the sound comes back
/// all the same.
#[test]
fn the_sound_comes_back_after_a_breakdown() {
    let mut rig = sharing(ShareSource::Screen);
    act(&mut rig, WATCH);
    rig.ready();
    rig.run(100);
    let broken = PlayerEvent::Failed(crate::player::PlayerFault::Broken);
    rig.page_says(broken);
    let mut heard = Vec::new();
    for _ in 0..3 {
        heard.push(wait(&mut rig, Duration::from_millis(1000)));
    }
    assert_eq!(heard.concat(), ["sound"]);
    assert_eq!(heard[0], [""; 0], "its last sounds are left time");
}

/// A shared window sends its own sound alone, and a share without sound has
/// none: nothing to silence.
#[test]
fn a_window_or_a_silent_share_is_left_alone() {
    let mut rig = sharing(ShareSource::Window);
    assert_eq!(act(&mut rig, WATCH), ["open"]);
    assert_eq!(note(&rig), None);

    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    go_live(&mut rig.harness, ShareAudio::Silent);
    rig.play(7);
    assert_eq!(act(&mut rig, WATCH), ["open"]);
}

/// A share started while I watch is silent from its first sound; once it is
/// over, nothing is left of it.
#[test]
fn a_share_started_while_i_watch_is_silent_at_once() {
    let mut rig = Rig::watching(Role::Member);
    let open = LauncherIntent::Open(LauncherTab::Screens);
    rig.intent(Intent::Launcher(open));
    answered(&mut rig.harness, LauncherEvent::Listed(None));
    rig.intent(Intent::Launcher(LauncherIntent::PickInSystem));
    let opened = LauncherEvent::Opened(Ok((ShareSource::Screen, ShareAudio::WithAudio)));
    answered(&mut rig.harness, opened);
    rig.intent(Intent::Launcher(LauncherIntent::Next));
    // The launcher was over the player for longer than its last sounds.
    for _ in 0..12 {
        wait(&mut rig, Duration::from_millis(250));
    }
    let commands = rig.harness.intent(Intent::Launcher(LauncherIntent::Share));
    assert_eq!(steps(&commands), ["silence"]);
    let begun = |command: &Command| matches!(command, Command::Share(ShareCommand::Begin(_)));
    assert!(!commands.iter().any(begun), "nothing of it went out yet");
    rig.carry_out(commands);
    let stop = Intent::Share(ShareIntent::Stop);
    assert_eq!(act(&mut rig, stop), ["sound"]);
}
