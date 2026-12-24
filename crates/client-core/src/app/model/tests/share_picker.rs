//! Share source picker, without a network: client list
//! (Windows), system picker (macOS), quality (F121), cancellation.

use disvoice_protocol::{Role, ShareAudio, ShareSource};

use super::share::{A, in_voice, share_commands};
use super::{SALON, channel};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::ShareEvent;
use crate::app::view::PickerStageView;
use crate::media::{
    Definition, PickError, PickRequest, Smoothness, SourceKey, SourceOption, SourceTitle,
};
use crate::servers::{ServerEventKind, VoiceStatus};

/// Window listed by the client picker.
pub(super) fn window(key: u64, title: &str) -> SourceOption {
    SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Window,
        title: SourceTitle::Window(title.into()),
        process: Some("notes.exe".into()),
    }
}

/// Client picker (Windows): sources listed, adjustable quality,
/// source designated by its key, choice cancelled without a message, failure said.
#[test]
fn the_client_drawn_picker_lists_sources_and_reports_failures() {
    let mut harness = in_voice(Role::Member);
    harness.intent(Intent::Share(ShareIntent::Open));
    let listed = ShareEvent::Listed(Some(vec![window(41, "Notes")]));
    harness.model.share_event(listed, &harness.states);
    harness.intent(Intent::Share(ShareIntent::ToggleDefinition));
    harness.intent(Intent::Share(ShareIntent::ToggleSmoothness));
    let picker = harness.view().share.picker.expect("picker");
    let PickerStageView::List(items) = &picker.stage else {
        panic!("liste attendue : {picker:?}");
    };
    assert_eq!(items[0].detail, "Fenêtre · notes.exe");
    assert_eq!(picker.definition, "Définition : Source (jusqu'à 1440p)");
    assert_eq!(picker.smoothness, "Rythme : Fluide (60 images/s)");
    let out_of_list = harness.intent(Intent::Share(ShareIntent::Pick(3)));
    assert!(out_of_list.is_empty());
    let commands = harness.intent(Intent::Share(ShareIntent::Pick(0)));
    assert!(matches!(
        share_commands(&commands).as_slice(),
        [ShareCommand::Open { request: PickRequest::Listed(SourceKey(41)), quality }]
            if *quality == harness.model.share.quality
    ));

    let cancelled = ShareEvent::Opened(Err(PickError::Cancelled));
    harness.model.share_event(cancelled, &harness.states);
    assert!(harness.view().share.picker.is_none() && harness.view().notice.is_none());

    harness.intent(Intent::Share(ShareIntent::Open));
    harness
        .model
        .share_event(ShareEvent::Listed(None), &harness.states);
    harness.intent(Intent::Share(ShareIntent::OpenSystemPicker));
    let failed = ShareEvent::Opened(Err(PickError::Failed("autorisation refusée".into())));
    harness.model.share_event(failed, &harness.states);
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Source impossible à partager : autorisation refusée")
    );
}

/// F451, F452: a source gone or minimised since it was listed is said in
/// plain words, and the picker closes.
#[test]
fn a_source_lost_before_its_choice_is_said() {
    let cases = [
        (PickError::Gone, "La source choisie n'existe plus"),
        (
            PickError::Minimized,
            "La fenêtre choisie est réduite : restaurez-la pour la partager",
        ),
    ];
    for (error, notice) in cases {
        let mut harness = in_voice(Role::Member);
        harness.intent(Intent::Share(ShareIntent::Open));
        let listed = ShareEvent::Listed(Some(vec![window(1, "Notes")]));
        harness.model.share_event(listed, &harness.states);
        harness.intent(Intent::Share(ShareIntent::Pick(0)));
        let lost = ShareEvent::Opened(Err(error));
        harness.model.share_event(lost, &harness.states);
        assert_eq!(harness.view().notice.as_deref(), Some(notice));
        assert!(harness.view().share.picker.is_none());
    }
}

/// Esc closes the picker at any step; a source being
/// opened is dropped, including during the system picker: if
/// its response never arrives, nothing stays blocked behind the veil.
#[test]
fn escape_always_closes_the_picker() {
    let mut harness = in_voice(Role::Member);
    harness.intent(Intent::Share(ShareIntent::Open));
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(harness.view().share.picker.is_none());

    harness.intent(Intent::Share(ShareIntent::Open));
    let listed = ShareEvent::Listed(Some(vec![window(1, "Notes")]));
    harness.model.share_event(listed, &harness.states);
    harness.intent(Intent::Share(ShareIntent::Pick(0)));
    let commands = harness.intent(Intent::Cancel);
    assert_eq!(share_commands(&commands), vec![ShareCommand::Discard]);
    assert!(harness.view().share.picker.is_none());

    harness.intent(Intent::Share(ShareIntent::Open));
    harness
        .model
        .share_event(ShareEvent::Listed(None), &harness.states);
    harness.intent(Intent::Share(ShareIntent::OpenSystemPicker));
    let commands = harness.intent(Intent::Share(ShareIntent::CancelPicker));
    assert_eq!(share_commands(&commands), vec![ShareCommand::Discard]);
    assert!(harness.view().share.picker.is_none());
    // Late system choice after the cancellation: dropped, nothing announced.
    let late = ShareEvent::Opened(Ok((ShareSource::Screen, ShareAudio::Silent)));
    let commands = harness.model.share_event(late, &harness.states);
    assert_eq!(share_commands(&commands), vec![ShareCommand::Discard]);
    assert!(harness.view().share.sending.is_none());
}

/// Voice lost during the system picker: everything closes; back,
/// a new "Share" starts from a fresh picker.
#[test]
fn losing_voice_during_the_system_picker_allows_a_new_share() {
    let mut harness = in_voice(Role::Member);
    harness.intent(Intent::Share(ShareIntent::Open));
    harness
        .model
        .share_event(ShareEvent::Listed(None), &harness.states);
    harness.intent(Intent::Share(ShareIntent::OpenSystemPicker));
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    let commands = harness.event(A, ServerEventKind::Voice(dropped));
    assert_eq!(share_commands(&commands), vec![ShareCommand::Close]);
    assert!(harness.view().share.picker.is_none());

    let back = VoiceStatus::Connected(channel(SALON));
    harness.event(A, ServerEventKind::Voice(back));
    let commands = harness.intent(Intent::Share(ShareIntent::Open));
    assert_eq!(share_commands(&commands), vec![ShareCommand::ListSources]);
}

/// System picker (macOS): the quality is set before opening it
/// (F121), and goes with the open request.
#[test]
fn quality_is_chosen_before_the_system_picker_opens() {
    let mut harness = in_voice(Role::Member);
    harness.intent(Intent::Share(ShareIntent::Open));
    harness
        .model
        .share_event(ShareEvent::Listed(None), &harness.states);
    let picker = harness.view().share.picker.expect("picker");
    assert_eq!(picker.stage, PickerStageView::System);
    assert!(picker.can_change_quality);
    harness.intent(Intent::Share(ShareIntent::ToggleDefinition));
    harness.intent(Intent::Share(ShareIntent::ToggleSmoothness));
    let commands = harness.intent(Intent::Share(ShareIntent::OpenSystemPicker));
    assert!(matches!(
        share_commands(&commands).as_slice(),
        [ShareCommand::Open { request: PickRequest::System(None), quality }]
            if quality.definition == Definition::Source && quality.smoothness == Smoothness::Fluid
    ));
}
