//! Change of source or quality while sharing, without a network (F456, F458,
//! F486): the launcher opened on what is shared, what replaces it at "Share"
//! only, and the share that goes on when it cannot.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareDefinition, ShareSource,
    ShareStopReason, VideoDefinition, VideoEvent, VideoLimits, VideoRequest,
};

use super::launcher::{settings, shown, window};
use super::share::{A, answered, go_live, in_voice, launcher, share_commands, share_request};
use super::webcam::filming;
use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{LauncherIntent, LauncherTab};
use crate::app::model::{LauncherEvent, Previewed, ShareEvent};
use crate::app::view::{LauncherBodyView, LauncherPreviewView};
use crate::i18n::Translated;
use crate::media::{Definition, PickError, PickRequest, ShareQuality, SourceKey, VideoId};
use crate::servers::RequestError;

/// Sharing the window "Notes", listed by the client, with its sound.
fn sharing_notes() -> Harness {
    let mut harness = in_voice(Role::Member);
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Windows));
    let listed = vec![window(7, "Notes"), window(8, "Plan")];
    answered(&mut harness, LauncherEvent::Listed(Some(listed)));
    super::launcher::choose(&mut harness, 7);
    launcher(&mut harness, LauncherIntent::Next);
    launcher(&mut harness, LauncherIntent::Share);
    answer(&mut harness, ShareRequest::Start, Ok(()));
    harness
}

fn answer(harness: &mut Harness, why: ShareRequest, result: Result<(), ErrorCode>) -> Vec<Command> {
    let result = result.map_err(RequestError::Rejected);
    let model = &mut harness.model;
    model.request_answered(A, Purpose::Share(why), result, &harness.states)
}

fn engine(harness: &mut Harness, event: ShareEvent) -> Vec<Command> {
    harness.model.share_event(event, &harness.states)
}

fn window_open(audio: ShareAudio) -> LauncherEvent {
    super::launcher::opened(audio)
}

fn update(source: ShareSource, audio: ShareAudio) -> ClientMessage {
    ClientMessage::Video(VideoRequest::UpdateShare { source, audio })
}

fn change(harness: &mut Harness) {
    assert!(launcher(harness, LauncherIntent::Change).is_empty());
}

fn tab_shown(harness: &Harness) -> LauncherTab {
    let tabs = shown(harness).tabs.into_iter();
    let mut tabs = tabs.filter(|tab| tab.shown);
    tabs.next().expect("a tab").tab
}

fn previewed(harness: &Harness) -> Option<Previewed> {
    harness.model.launcher_needs(&harness.states).preview
}

/// Definition shown, and whether the sound is on.
fn chosen_settings(harness: &Harness) -> (String, bool) {
    let settings = settings(harness);
    let sound = settings.sound.expect("sound of a share").on;
    (settings.selects[0].value.clone(), sound)
}

fn with(definition: Definition) -> ShareQuality {
    ShareQuality {
        definition,
        ..ShareQuality::default()
    }
}

/// "720p" chosen while the window is shared, and seen in the preview.
fn smaller(harness: &mut Harness) {
    change(harness);
    let commands = launcher(harness, LauncherIntent::SetDefinition(Definition::Hd));
    let again = ShareCommand::Recapture(with(Definition::Hd));
    assert_eq!(share_commands(&commands), [again]);
    assert!(answered(harness, window_open(ShareAudio::WithAudio)).is_empty());
}

/// F456, F458: the row opens the settings of what is shared, already in the
/// preview: nothing is opened, captured nor sent. As it is, "Share" changes
/// nothing; closed, the share goes on.
#[test]
fn change_opens_the_settings_of_what_is_shared() {
    let mut harness = sharing_notes();
    change(&mut harness);
    assert_eq!(tab_shown(&harness), LauncherTab::Windows);
    assert_eq!(settings(&harness).name, "Notes");
    assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
    let mine = VideoId::share(user(ME));
    assert_eq!(shown(&harness).preview, LauncherPreviewView::Video(mine));
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
    assert!(harness.view().launcher.is_none());

    change(&mut harness);
    assert!(launcher(&mut harness, LauncherIntent::Close).is_empty());
    change(&mut harness);
    // Another tab: the capture of the share is not the launcher's to stop.
    let screens = LauncherIntent::ShowTab(LauncherTab::Screens);
    assert!(launcher(&mut harness, screens).is_empty());
    assert_eq!(previewed(&harness), None, "nothing chosen there");
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Windows));
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    assert!(harness.view().share.sending.expect("shared").live);
}

/// F456: another quality never opens the source nor the picker of the system
/// again; the server is told at "Share", and the engine replaces the old one
/// after its `ack`.
#[test]
fn another_quality_replaces_the_share_without_choosing_again() {
    let mut harness = in_voice(Role::Member);
    // Chosen in the picker of the system.
    go_live(&mut harness, ShareAudio::WithAudio);
    change(&mut harness);
    assert_eq!(tab_shown(&harness), LauncherTab::Screens);
    let to_hd = LauncherIntent::SetDefinition(Definition::Hd);
    let commands = launcher(&mut harness, to_hd);
    assert_eq!(share_request(&commands), None);
    let again = ShareCommand::Recapture(with(Definition::Hd));
    assert_eq!(share_commands(&commands), [again]);
    assert!(shown(&harness).forward.intent.is_none(), "not seen yet");
    assert_eq!(
        previewed(&harness),
        Some(Previewed::Share),
        "the old one still"
    );
    let opened = LauncherEvent::Opened(Ok((ShareSource::Screen, ShareAudio::WithAudio)));
    assert!(answered(&mut harness, opened).is_empty());
    assert_eq!(previewed(&harness), Some(Previewed::Source));

    let commands = launcher(&mut harness, LauncherIntent::Share);
    let announce = ShareCommand::Announce(ShareAudio::WithAudio);
    assert_eq!(share_commands(&commands), [announce]);
    let told = update(ShareSource::Screen, ShareAudio::WithAudio);
    assert_eq!(share_request(&commands), Some((told, ShareRequest::Update)));
    assert!(harness.view().share.sending.expect("goes on").live);
    let commands = answer(&mut harness, ShareRequest::Update, Ok(()));
    assert_eq!(share_commands(&commands), [ShareCommand::Replace]);
    assert!(engine(&mut harness, ShareEvent::Changed).is_empty());
    change(&mut harness);
    assert_eq!(chosen_settings(&harness), ("720p".into(), true));
}

/// F456: another source, back at the choice: the shared one stays in the
/// preview and goes on until the new one is shared in its place.
#[test]
fn another_source_replaces_the_shared_one_at_share_only() {
    let mut harness = sharing_notes();
    change(&mut harness);
    launcher(&mut harness, LauncherIntent::Back);
    let listed = vec![window(7, "Notes"), window(8, "Plan")];
    answered(&mut harness, LauncherEvent::Listed(Some(listed)));
    let LauncherBodyView::Sources { tiles, .. } = shown(&harness).body else {
        panic!("sources expected");
    };
    let chosen: Vec<_> = tiles.iter().map(|tile| tile.chosen).collect();
    assert_eq!(chosen, [true, false], "the one in progress");

    let pick = LauncherIntent::PickSource(SourceKey(8));
    let commands = launcher(&mut harness, pick);
    let open = ShareCommand::Open {
        request: PickRequest::Listed(SourceKey(8)),
        quality: ShareQuality::default(),
    };
    assert_eq!(share_commands(&commands), [open]);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    answered(&mut harness, window_open(ShareAudio::Silent));
    assert_eq!(previewed(&harness), Some(Previewed::Source));
    launcher(&mut harness, LauncherIntent::Next);
    let commands = launcher(&mut harness, LauncherIntent::Share);
    let told = update(ShareSource::Window, ShareAudio::Silent);
    assert_eq!(share_request(&commands), Some((told, ShareRequest::Update)));
    answer(&mut harness, ShareRequest::Update, Ok(()));
    let silent = |harness: &Harness| harness.view().share.sending.expect("live").silent;
    assert_eq!(silent(&harness), None, "the old one still");
    engine(&mut harness, ShareEvent::Changed);
    assert!(silent(&harness).is_some());
    change(&mut harness);
    assert_eq!(settings(&harness).name, "Plan");
}

/// F454, F456: the sound is left out then put back without choosing the source
/// again. Its switch takes nothing away from the share before "Share".
#[test]
fn the_sound_is_changed_while_sharing() {
    let mut harness = sharing_notes();
    for (sound, silent) in [(ShareAudio::Silent, true), (ShareAudio::WithAudio, false)] {
        change(&mut harness);
        let commands = launcher(&mut harness, LauncherIntent::ToggleSound);
        let again = ShareCommand::Recapture(ShareQuality::default());
        assert_eq!(share_commands(&commands), [again]);
        assert_eq!(share_request(&commands), None);
        answered(&mut harness, window_open(ShareAudio::WithAudio));
        let commands = launcher(&mut harness, LauncherIntent::Share);
        assert_eq!(share_commands(&commands), [ShareCommand::Announce(sound)]);
        let told = update(ShareSource::Window, sound);
        assert_eq!(share_request(&commands), Some((told, ShareRequest::Update)));
        answer(&mut harness, ShareRequest::Update, Ok(()));
        engine(&mut harness, ShareEvent::Changed);
        let sending = harness.view().share.sending.expect("live");
        assert_eq!(sending.silent.is_some(), silent);
    }
}

/// F458: a screen and the webcam together: the screen first, and the tab says
/// which one is changed; the webcam alone, its own settings.
#[test]
fn the_tab_says_which_of_the_two_is_changed() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    change(&mut harness);
    assert_eq!(tab_shown(&harness), LauncherTab::Cameras);
    assert_eq!(previewed(&harness), Some(Previewed::Webcam));
    assert!(settings(&harness).sound.is_none(), "those of a camera");
    launcher(&mut harness, LauncherIntent::Close);

    go_live(&mut harness, ShareAudio::WithAudio);
    change(&mut harness);
    assert_eq!(tab_shown(&harness), LauncherTab::Screens);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Cameras));
    assert_eq!(previewed(&harness), Some(Previewed::Webcam));
}

/// F456: the new source does not open: said in the launcher, where the shared
/// one is still chosen, with its own settings; nothing was told to the server.
#[test]
fn a_source_that_does_not_open_leaves_the_share_as_it_is() {
    let mut harness = sharing_notes();
    for action in [
        LauncherIntent::SetDefinition(Definition::Hd),
        LauncherIntent::ToggleSound,
    ] {
        change(&mut harness);
        launcher(&mut harness, action);
        let refused = LauncherEvent::Opened(Err(PickError::Failed("refusé".into())));
        assert!(answered(&mut harness, refused).is_empty());
        let said = shown(&harness).problem;
        let text = "Source impossible à partager : refusé";
        assert_eq!(said.as_deref(), Some(text));
        assert_eq!(previewed(&harness), Some(Previewed::Share));
        assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
        assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
        assert!(harness.view().share.sending.expect("goes on").live);
    }
}

/// F458: a setting seen then given up is not taken for the one in progress.
#[test]
fn settings_given_up_are_not_those_in_progress() {
    let mut harness = sharing_notes();
    smaller(&mut harness);
    let commands = launcher(&mut harness, LauncherIntent::ToggleSound);
    assert!(share_commands(&commands).is_empty(), "captured already");
    let commands = launcher(&mut harness, LauncherIntent::Close);
    assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
    change(&mut harness);
    assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
}

/// F456: refused by the server: the new source is released, the old one goes
/// on, and a message says it.
#[test]
fn a_change_refused_by_the_server_leaves_the_old_source() {
    let mut harness = sharing_notes();
    smaller(&mut harness);
    launcher(&mut harness, LauncherIntent::Share);
    let refused = Err(ErrorCode::Forbidden);
    let commands = answer(&mut harness, ShareRequest::Update, refused);
    assert_eq!(share_commands(&commands), [ShareCommand::KeepCurrent]);
    let view = harness.view();
    let notice = "Changement impossible, votre partage continue comme avant : \
                  le droit de partager de ce canal ne vous le permet pas";
    assert_eq!(view.notice.as_deref(), Some(notice));
    assert!(view.share.sending.expect("goes on").live);
    change(&mut harness);
    assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
}

/// F456: gone between the click and the `ack`: the old one goes on, a message
/// says it, and the server is told of the old one again.
#[test]
fn a_source_gone_after_the_click_leaves_the_old_one_announced() {
    let mut harness = sharing_notes();
    change(&mut harness);
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    answered(&mut harness, LauncherEvent::Listed(None));
    launcher(&mut harness, LauncherIntent::PickInSystem);
    let opened = LauncherEvent::Opened(Ok((ShareSource::Screen, ShareAudio::Silent)));
    answered(&mut harness, opened);
    launcher(&mut harness, LauncherIntent::Next);
    launcher(&mut harness, LauncherIntent::Share);
    answer(&mut harness, ShareRequest::Update, Ok(()));
    let reason = Translated::new(|_| "arrêtée".to_owned());
    let commands = engine(&mut harness, ShareEvent::ChangeRefused(reason));
    let back = update(ShareSource::Window, ShareAudio::WithAudio);
    assert_eq!(
        share_request(&commands),
        Some((back, ShareRequest::UpdateBack))
    );
    let notice = "Changement impossible, votre partage continue comme avant : arrêtée";
    assert_eq!(harness.view().notice.as_deref(), Some(notice));
    change(&mut harness);
    assert_eq!(settings(&harness).name, "Notes");
}

/// F456: one change at a time: "Share" waits for the previous one. The
/// launcher opened meanwhile follows what is shared in the end, and drops a
/// second capture of what no longer is.
#[test]
fn a_second_change_waits_for_the_first() {
    let mut harness = sharing_notes();
    smaller(&mut harness);
    launcher(&mut harness, LauncherIntent::Share);
    change(&mut harness);
    assert_eq!(chosen_settings(&harness).0, "1080p", "until it is made");
    let source = LauncherIntent::SetDefinition(Definition::Source);
    launcher(&mut harness, source);
    answered(&mut harness, window_open(ShareAudio::WithAudio));
    assert!(shown(&harness).forward.intent.is_none());
    assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
    answer(&mut harness, ShareRequest::Update, Ok(()));
    let commands = engine(&mut harness, ShareEvent::Changed);
    assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    assert_eq!(chosen_settings(&harness).0, "720p");
    assert!(shown(&harness).forward.intent.is_some());
}

/// F456: the settings of the launcher opened meanwhile become those of the
/// change once it is made: a sound just left out does not come back. Another
/// source being opened there stays wanted.
#[test]
fn a_launcher_opened_during_a_change_follows_it() {
    let mut harness = sharing_notes();
    change(&mut harness);
    launcher(&mut harness, LauncherIntent::ToggleSound);
    answered(&mut harness, window_open(ShareAudio::WithAudio));
    launcher(&mut harness, LauncherIntent::Share);
    change(&mut harness);
    assert!(chosen_settings(&harness).1, "until it is made");
    launcher(&mut harness, LauncherIntent::SetDefinition(Definition::Hd));
    answered(&mut harness, window_open(ShareAudio::WithAudio));
    launcher(&mut harness, LauncherIntent::Back);
    let listed = vec![window(7, "Notes"), window(8, "Plan")];
    answered(&mut harness, LauncherEvent::Listed(Some(listed)));
    launcher(&mut harness, LauncherIntent::PickSource(SourceKey(8)));
    answer(&mut harness, ShareRequest::Update, Ok(()));
    let commands = engine(&mut harness, ShareEvent::Changed);
    assert_eq!(share_commands(&commands), [ShareCommand::DropPreview]);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    answered(&mut harness, window_open(ShareAudio::WithAudio));
    launcher(&mut harness, LauncherIntent::Next);
    assert_eq!(settings(&harness).name, "Plan", "still wanted");
    // Captured as it was asked for, without the sound just left out.
    assert_eq!(chosen_settings(&harness), ("720p".into(), false));
}

/// F456: the old source closed while the new one is on its way: the share goes
/// on with the new one. Closed without a change, it stops.
#[test]
fn an_old_source_that_closes_does_not_stop_the_change() {
    let mut harness = sharing_notes();
    smaller(&mut harness);
    launcher(&mut harness, LauncherIntent::Share);
    assert!(engine(&mut harness, ShareEvent::SourceEnded).is_empty());
    let commands = answer(&mut harness, ShareRequest::Update, Ok(()));
    assert_eq!(share_commands(&commands), [ShareCommand::Replace]);
    engine(&mut harness, ShareEvent::Changed);
    assert!(harness.view().share.sending.expect("goes on").live);
    let commands = engine(&mut harness, ShareEvent::SourceEnded);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
}

/// F454: a quality lowered by the server is not forgotten by a change, even
/// once the server allows more.
#[test]
fn a_kept_quality_survives_a_change() {
    let limited = |definition| {
        let limits = VideoLimits {
            share_definition: ShareDefinition::new(definition).unwrap(),
            ..VideoLimits::default()
        };
        ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits })
    };
    let mut harness = in_voice(Role::Member);
    harness.model.interface.video.definition = Definition::Source;
    harness.message(A, limited(VideoDefinition::P1080));
    go_live(&mut harness, ShareAudio::WithAudio);
    harness.message(A, limited(VideoDefinition::P1440));
    change(&mut harness);
    assert_eq!(chosen_settings(&harness).0, "1080p", "the one in progress");
    let kept = harness.model.interface.video.definition;
    assert_eq!(kept, Definition::Source);
}

/// The share stops while its change is prepared: a second capture of it goes
/// too, and a late answer changes nothing.
#[test]
fn a_share_that_stops_takes_its_change_with_it() {
    let stopped = ServerMessage::ShareStopped {
        user_id: user(ME),
        channel_id: channel(SALON),
        reason: ShareStopReason::StoppedByAdmin,
    };
    let mut harness = sharing_notes();
    smaller(&mut harness);
    let commands = harness.message(A, stopped.clone());
    let expected = [ShareCommand::StopSending, ShareCommand::Discard];
    assert_eq!(share_commands(&commands), expected);
    let nothing = "Votre choix s'affichera ici. Rien ne part avant « Partager ».";
    let text = LauncherPreviewView::Text(nothing.into());
    assert_eq!(shown(&harness).preview, text);
    launcher(&mut harness, LauncherIntent::Close);

    let mut harness = sharing_notes();
    smaller(&mut harness);
    launcher(&mut harness, LauncherIntent::Share);
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let commands = answer(&mut harness, ShareRequest::Update, Ok(()));
    assert!(share_commands(&commands).is_empty());
    assert!(engine(&mut harness, ShareEvent::Changed).is_empty());
    assert!(harness.view().share.sending.is_none());
}
