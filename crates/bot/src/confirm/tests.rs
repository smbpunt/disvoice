//! Codes, their expiry, and which actions are checked again at the
//! confirmation (F94, F262).

use disvoice_protocol::Id;

use super::*;

fn kick() -> ToolCall {
    ToolCall::Kick {
        user_id: Id::new(4).unwrap(),
    }
}

fn kick_proposal() -> Proposal {
    Proposal::Call(kick())
}

fn confirmations() -> Confirmations {
    Confirmations::new(ConfirmationDelay::new(Duration::from_secs(300)).unwrap())
}

#[test]
fn codes_use_the_readable_alphabet() {
    let code = ConfirmationCode::from_random([0, 31, 32, 255, 7, 100]);
    assert_eq!(code.as_str().len(), CODE_LENGTH);
    assert!(
        code.as_str()
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    );
    assert!(!code.as_str().contains(['0', 'O', '1', 'I', 'L']));
}

#[test]
fn only_destructive_calls_need_a_confirmation() {
    assert_eq!(
        destructive(&kick()),
        Some(Destructive::Kick(Id::new(4).unwrap()))
    );
    assert_eq!(destructive(&ToolCall::ReadConfig), None);
    assert_eq!(destructive(&ToolCall::ListUsers), None);
    assert_eq!(destructive(&ToolCall::ReadStorage), None);
}

/// F262: a cleanup allowed to delete waits for a confirmation; the plan
/// and a cleanup refused by default go through.
#[test]
fn allowed_cleanup_needs_a_confirmation() {
    let target = CleanupAction::ChannelMessages {
        channel_id: Id::new(3).unwrap(),
    };
    let apply = |deletions| ToolCall::ApplyCleanup { target, deletions };
    assert_eq!(
        destructive(&apply(DeletionPolicy::Allow)),
        Some(Destructive::Cleanup(target))
    );
    assert_eq!(destructive(&apply(DeletionPolicy::Refuse)), None);
    assert_eq!(destructive(&ToolCall::PlanCleanup { target }), None);
}

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// Emptying a channel is not invalidated by later messages; a file
/// cleanup and the purge of the direct messages (F371) keep their count.
#[test]
fn only_file_cleanups_and_the_purge_are_checked_again() {
    let planned = count(3, 0, 0);
    let channel = CleanupAction::ChannelMessages {
        channel_id: Id::new(2).unwrap(),
    };
    let apply = ToolCall::ApplyCleanup {
        target: channel,
        deletions: DeletionPolicy::Allow,
    };
    assert_eq!(Proposal::cleanup(channel, planned), Proposal::Call(apply));
    let files = [
        CleanupAction::ChannelFiles {
            channel_id: Id::new(2).unwrap(),
        },
        CleanupAction::FilesOlderThan {
            days: disvoice_protocol::Days::new(30).unwrap(),
        },
        CleanupAction::File {
            file_id: Id::new(9).unwrap(),
        },
        CleanupAction::DirectMessagesOlderThan {
            days: disvoice_protocol::Days::new(7).unwrap(),
        },
    ];
    for target in files {
        assert_eq!(
            Proposal::cleanup(target, planned),
            Proposal::Cleanup { target, planned },
            "{target:?}"
        );
    }
}

/// A file cleanup whose count changed is refused, with a new code
/// unless nothing would leave any more.
#[test]
fn a_changed_file_count_is_refused() {
    let planned = count(0, 2, 2048);
    assert_eq!(recheck(planned, planned), Recheck::Unchanged);
    assert_eq!(recheck(planned, count(0, 3, 4096)), Recheck::Changed);
    assert_eq!(recheck(planned, count(0, 2, 2049)), Recheck::Changed);
    assert_eq!(recheck(planned, count(0, 1, 1024)), Recheck::Changed);
    assert_eq!(
        recheck(planned, CleanupCount::default()),
        Recheck::NothingLeft
    );
}

#[test]
fn right_code_in_time_confirms_once() {
    let now = Instant::now();
    let mut confirmations = confirmations();
    let code = ConfirmationCode::from_random([1, 2, 3, 4, 5, 6]);
    confirmations.propose(code.clone(), kick_proposal(), now);
    assert_eq!(confirmations.answer("bonjour", now), Answer::NotACommand);
    assert_eq!(
        confirmations.answer("confirmer ZZZZZZ", now),
        Answer::Unknown
    );
    let answer = format!("  Confirmer {} ", code.as_str().to_lowercase());
    assert_eq!(
        confirmations.answer(&answer, now + Duration::from_secs(10)),
        Answer::Confirmed(kick_proposal())
    );
    let again = format!("confirmer {}", code.as_str());
    assert_eq!(
        confirmations.answer(&again, now),
        Answer::Unknown,
        "single use"
    );
}

#[test]
fn expired_code_does_nothing() {
    let now = Instant::now();
    let mut confirmations = confirmations();
    let code = ConfirmationCode::from_random([9; 6]);
    confirmations.propose(code.clone(), kick_proposal(), now);
    let answer = format!("confirmer {}", code.as_str());
    assert_eq!(
        confirmations.answer(&answer, now + Duration::from_secs(300)),
        Answer::Expired
    );
}

#[test]
fn pending_actions_are_bounded() {
    let now = Instant::now();
    let mut confirmations = confirmations();
    for n in 0..=MAX_PENDING as u8 {
        let code = ConfirmationCode::from_random([n; 6]);
        confirmations.propose(code, kick_proposal(), now);
    }
    let first = ConfirmationCode::from_random([0; 6]);
    let answer = format!("confirmer {}", first.as_str());
    assert_eq!(confirmations.answer(&answer, now), Answer::Unknown);
}

/// Emptying a channel is not counted again: the guard is the code's
/// lifetime (2 minutes by default). Once expired, the code does nothing,
/// is consumed, and the cleanup must be asked for again.
#[test]
fn expired_channel_cleanup_must_be_asked_again() {
    let target = CleanupAction::ChannelMessages {
        channel_id: Id::new(2).unwrap(),
    };
    let proposal = Proposal::cleanup(target, count(3, 0, 0));
    let delay = Duration::from_secs(120);
    let mut confirmations = Confirmations::new(ConfirmationDelay::new(delay).unwrap());
    let now = Instant::now();

    let late = ConfirmationCode::from_random([3; 6]);
    confirmations.propose(late.clone(), proposal.clone(), now);
    let answer = format!("confirmer {}", late.as_str());
    assert_eq!(confirmations.answer(&answer, now + delay), Answer::Expired);
    assert_eq!(
        confirmations.answer(&answer, now + delay),
        Answer::Unknown,
        "an expired code is consumed"
    );

    let asked_again = now + delay + Duration::from_secs(5);
    let fresh = ConfirmationCode::from_random([4; 6]);
    confirmations.propose(fresh.clone(), proposal.clone(), asked_again);
    let answer = format!("confirmer {}", fresh.as_str());
    assert_eq!(
        confirmations.answer(&answer, asked_again + delay - Duration::from_secs(1)),
        Answer::Confirmed(proposal)
    );
}
