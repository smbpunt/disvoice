//! `screen` session lost, voice still there (F476): the outgoing share
//! resumes, with the watched one if there is one, a few times in a row.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ShareAudio};

use super::share::{A, go_live, in_voice, share_commands, share_request};
use super::share_watch::{receive, two_shares, watch, watch_answer};
use super::{BOB, Harness};
use crate::app::command::{Command, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::ShareEvent;
use crate::app::model::share::MAX_RETRIES;

fn lost(harness: &mut Harness) -> Vec<Command> {
    harness
        .model
        .share_event(ShareEvent::SessionLost, &harness.states)
}

/// Resumed as many times as for a viewer; an established session resets the
/// count. Beyond that, the share stops and the message says so.
#[test]
fn an_outgoing_share_resumes_a_few_times_then_stops() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    for round in 0..2 {
        for _ in 0..MAX_RETRIES - round {
            let commands = lost(&mut harness);
            assert_eq!(share_commands(&commands), [ShareCommand::Resume(A)]);
            assert!(share_request(&commands).is_none(), "nothing to announce");
            let view = harness.view();
            assert!(view.share.sending.is_some_and(|sending| sending.live));
            assert!(view.notice.is_none());
        }
        if round == 0 {
            let up = ShareEvent::SessionUp;
            harness.model.share_event(up, &harness.states);
            lost(&mut harness);
        }
    }
    let commands = lost(&mut harness);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    assert!(matches!(
        share_request(&commands),
        Some((ClientMessage::StopShare { .. }, ShareRequest::Stop))
    ));
    let view = harness.view();
    assert!(view.share.sending.is_none());
    assert_eq!(
        view.said(),
        Some("Partage interrompu : liaison vidéo perdue")
    );
}

/// Sharing and watching: one session, one count for both.
#[test]
fn a_share_and_the_one_watched_resume_together() {
    let mut harness = two_shares();
    go_live(&mut harness, ShareAudio::Silent);
    watch(&mut harness, BOB);
    for _ in 0..MAX_RETRIES {
        let commands = lost(&mut harness);
        let both = [ShareCommand::Resume(A), receive(BOB, 1)];
        assert_eq!(share_commands(&commands), both);
        watch_answer(&mut harness, &[BOB], Ok(())).clear();
    }
    let commands = lost(&mut harness);
    // The session that received is already gone.
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let view = harness.view();
    assert!(view.share.viewers.is_empty() && view.share.sending.is_none());
    // One text for the link lost, not one for each of what it carried.
    let once = "Partage interrompu : liaison vidéo perdue";
    assert_eq!(harness.view().said(), Some(once));
    harness.close_notice();
    assert_eq!(harness.view().said(), None);

    // Stopped while the link was down: nothing left to resume.
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::Silent);
    lost(&mut harness);
    let commands = harness.intent(Intent::Share(ShareIntent::Stop));
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    assert!(lost(&mut harness).is_empty());
}
