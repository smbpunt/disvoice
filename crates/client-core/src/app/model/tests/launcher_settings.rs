//! Second step of the launcher, without a network: definition, pace and sound
//! (F454), kept from one launch to the next under the limits of each server
//! (F472), then "Share".

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, FrameRate, ServerMessage, ShareAudio, ShareDefinition, ShareSource,
    VideoDefinition, VideoEvent, VideoLimits,
};

use super::Harness;
use super::launcher::{choose, listing, opened, settings, shown, window};
use super::share::{A, answered, launcher, share_commands, share_request};
use crate::app::command::{Command, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, SelectIntent};
use crate::app::model::LauncherEvent;
use crate::app::view::SelectView;
use crate::media::{Definition, PickError, PickRequest, ShareQuality, Smoothness, SourceKey};

const BEST: ShareQuality = ShareQuality {
    definition: Definition::Source,
    smoothness: Smoothness::Fluid,
};

/// The window 7 at the step of the settings.
fn at_settings() -> Harness {
    let mut harness = listing(Role::Member, vec![window(7, "Notes")]);
    choose(&mut harness, 7);
    launcher(&mut harness, LauncherIntent::Next);
    harness
}

fn labels(select: &SelectView) -> Vec<&str> {
    let options = select.options.iter();
    options.map(|option| option.label.as_str()).collect()
}

/// Definition and pace shown, and what they offer.
fn values(harness: &Harness) -> (String, String, usize, usize) {
    let [definition, pace] = settings(harness).selects.try_into().expect("two of them");
    let offered = (definition.options.len(), pace.options.len());
    (definition.value, pace.value, offered.0, offered.1)
}

fn saved(commands: &[Command]) -> Option<ShareQuality> {
    commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.video.quality()),
        _ => None,
    })
}

fn limit(harness: &mut Harness, definition: VideoDefinition, share_frame_rate: FrameRate) {
    let limits = VideoLimits {
        share_definition: ShareDefinition::new(definition).unwrap(),
        share_frame_rate,
        ..VideoLimits::default()
    };
    let changed = VideoEvent::VideoLimitsChanged { limits };
    harness.message(A, ServerMessage::Video(changed));
}

/// F454: both settings are dropdowns; a choice captures the same source again,
/// is saved, and "Share" waits for it.
#[test]
fn a_choice_of_quality_is_seen_before_it_is_shared() {
    let mut harness = at_settings();
    let view = settings(&harness);
    assert_eq!(view.name, "Notes");
    let [definition, pace] = &view.selects[..] else {
        panic!("two dropdowns: {view:?}");
    };
    assert_eq!(definition.title, "Définition");
    let offered = ["720p", "1080p", "Source (jusqu'à 1440p)"];
    assert_eq!(labels(definition), offered);
    assert_eq!(labels(pace), ["30 images/s", "60 images/s"]);
    assert_eq!(values(&harness).0, "1080p");

    // Through the dropdown itself, over the launcher.
    harness.intent(definition.opening().expect("values"));
    assert!(settings(&harness).selects[0].open.is_some());
    let commands = harness.intent(Intent::Select(SelectIntent::Choose(2)));
    let source = ShareQuality {
        definition: Definition::Source,
        ..ShareQuality::default()
    };
    assert_eq!(saved(&commands), Some(source));
    let recapture = [ShareCommand::Recapture(source)];
    assert_eq!(share_commands(&commands), recapture);
    assert_eq!(values(&harness).0, "Source (jusqu'à 1440p)");
    assert!(shown(&harness).forward.intent.is_none(), "not seen yet");
    // The second choice adds to the first, still being opened.
    let fluid = LauncherIntent::SetSmoothness(Smoothness::Fluid);
    let commands = launcher(&mut harness, fluid);
    assert_eq!(share_commands(&commands), [ShareCommand::Recapture(BEST)]);
    answered(&mut harness, opened(ShareAudio::WithAudio));
    assert!(shown(&harness).forward.intent.is_some());
    assert_eq!(settings(&harness).name, "Notes");

    // Refused by the system: the source goes on as it was.
    let hd = LauncherIntent::SetDefinition(Definition::Hd);
    launcher(&mut harness, hd);
    let refused = LauncherEvent::Opened(Err(PickError::Failed("refusé".into())));
    answered(&mut harness, refused);
    assert!(shown(&harness).problem.is_some());
    assert_eq!(values(&harness).0, "Source (jusqu'à 1440p)");
    assert!(shown(&harness).forward.intent.is_some());
}

/// F484: Escape closes the dropdown before the launcher.
#[test]
fn escape_closes_the_dropdown_first() {
    let mut harness = at_settings();
    let opening = settings(&harness).selects[1].opening();
    harness.intent(opening.expect("values"));
    harness.intent(Intent::Cancel);
    assert!(settings(&harness).selects[1].open.is_none());
    harness.intent(Intent::Cancel);
    assert!(harness.view().launcher.is_none());
}

/// F454, F472: a value above the limit is not offered; a choice kept above it
/// is brought down for this server, and is not forgotten.
#[test]
fn a_choice_above_the_limit_is_brought_down_but_kept() {
    let mut harness = at_settings();
    harness.model.interface.video.definition = BEST.definition;
    harness.model.interface.video.smoothness = BEST.smoothness;
    launcher(&mut harness, LauncherIntent::Back);
    limit(&mut harness, VideoDefinition::P720, FrameRate::Fps30);
    answered(
        &mut harness,
        LauncherEvent::Listed(Some(vec![window(8, "Plan")])),
    );
    let commands = launcher(&mut harness, LauncherIntent::PickSource(SourceKey(8)));
    let quality = ShareQuality {
        definition: Definition::Hd,
        smoothness: Smoothness::Standard,
    };
    let request = PickRequest::Listed(SourceKey(8));
    let open = ShareCommand::Open { request, quality };
    assert_eq!(share_commands(&commands), [open]);
    answered(&mut harness, opened(ShareAudio::WithAudio));
    launcher(&mut harness, LauncherIntent::Next);
    let lowest = ("720p".to_owned(), "30 images/s".to_owned(), 1, 1);
    assert_eq!(values(&harness), lowest);
    for above in [
        LauncherIntent::SetDefinition(Definition::FullHd),
        LauncherIntent::SetSmoothness(Smoothness::Fluid),
    ] {
        assert!(launcher(&mut harness, above).is_empty());
    }
    assert_eq!(harness.model.interface.video.quality(), BEST);

    // Raised again during the choice: the value of the capture stays, all are
    // offered; another server gets the choice kept.
    limit(&mut harness, VideoDefinition::P1440, FrameRate::Fps60);
    let raised = ("720p".to_owned(), "30 images/s".to_owned(), 3, 2);
    assert_eq!(values(&harness), raised);
    launcher(&mut harness, LauncherIntent::Back);
    let commands = launcher(&mut harness, LauncherIntent::PickSource(SourceKey(8)));
    assert!(commands.is_empty(), "already there");
    // One of the two chosen lower: the other is still kept.
    launcher(&mut harness, LauncherIntent::Next);
    limit(&mut harness, VideoDefinition::P1440, FrameRate::Fps30);
    let commands = launcher(
        &mut harness,
        LauncherIntent::SetDefinition(Definition::FullHd),
    );
    let kept = ShareQuality {
        definition: Definition::FullHd,
        ..BEST
    };
    assert_eq!(saved(&commands), Some(kept));
}

/// Limits lowered while the source is in the preview: the value shown follows,
/// and the share goes out under them (the encoders see to it).
#[test]
fn a_limit_lowered_during_the_choice_shows_at_once() {
    let mut harness = at_settings();
    limit(&mut harness, VideoDefinition::P720, FrameRate::Fps60);
    let (definition, _, offered, _) = values(&harness);
    assert_eq!((definition.as_str(), offered), ("720p", 1));
    assert!(shown(&harness).forward.intent.is_some());
}

/// F455: "Share" announces what is in the preview, with its sound, and closes
/// the launcher; the source comes before the announcement.
#[test]
fn share_announces_the_source_of_the_preview() {
    let mut harness = at_settings();
    let share = shown(&harness).forward;
    assert_eq!(share.label, "Partager");
    let commands = harness.intent(share.intent.expect("ready"));
    let audio = ShareAudio::WithAudio;
    assert_eq!(share_commands(&commands), [ShareCommand::Announce(audio)]);
    assert!(matches!(commands[0], Command::Share(_)));
    let source = ShareSource::Window;
    let start = ClientMessage::StartShare { source, audio };
    assert_eq!(share_request(&commands), Some((start, ShareRequest::Start)));
    let view = harness.view();
    assert!(view.launcher.is_none() && view.share.sending.is_some());
    assert!(
        launcher(&mut harness, LauncherIntent::Share).is_empty(),
        "clicked twice"
    );
}

/// F454, F122: the sound cut before "Share" is not announced, and the choice is
/// kept; a source whose sound is not captured says so.
#[test]
fn the_sound_can_be_left_out_before_sharing() {
    let mut harness = at_settings();
    let sound = settings(&harness).sound.expect("a share has a sound");
    assert_eq!((sound.label.as_str(), sound.on), ("Partager le son", true));
    let commands = harness.intent(sound.intent);
    assert!(matches!(&commands[..], [Command::SaveInterface(_)]));
    assert!(!settings(&harness).sound.expect("still there").on);
    let commands = launcher(&mut harness, LauncherIntent::Share);
    let silent = ShareAudio::Silent;
    assert_eq!(share_commands(&commands), [ShareCommand::Announce(silent)]);
    assert!(matches!(
        share_request(&commands),
        Some((ClientMessage::StartShare { audio, .. }, _)) if audio == silent
    ));
    let said = |harness: &Harness| harness.view().share.sending.expect("shared").silent;
    assert_eq!(said(&harness).as_deref(), Some("Sans son"), "by choice");

    let mut harness = listing(Role::Member, vec![window(7, "Notes")]);
    launcher(&mut harness, LauncherIntent::PickSource(SourceKey(7)));
    answered(&mut harness, opened(silent));
    launcher(&mut harness, LauncherIntent::Next);
    let sound = settings(&harness).sound.expect("a share has a sound");
    let missing = "Le système ne capture pas le son de cette source";
    assert_eq!((sound.on, sound.missing.as_deref()), (false, Some(missing)));
    // Left out or not, the system is the one that does not have it.
    launcher(&mut harness, LauncherIntent::ToggleSound);
    launcher(&mut harness, LauncherIntent::Share);
    let missing = "Sans son : le système ne capture pas le son de cette source";
    assert_eq!(said(&harness).as_deref(), Some(missing));
}

/// Another tab chosen from the settings: back to the choice, and the source is
/// released.
#[test]
fn another_tab_releases_the_source() {
    let mut harness = at_settings();
    let commands = launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
    let view = shown(&harness);
    assert!(view.back.is_none() && view.forward.intent.is_none());
    let same = launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    assert!(same.is_empty());
}
