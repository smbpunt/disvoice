//! The agreement that the server asks for before shorter durations (F614): given
//! for exactly what was shown and confirmed, once.

use disvoice_protocol::{
    BoundedList, CleanupCount, Impact, ImpactId, ImpactKind, KeepChange, KeepChanges, Kept,
    RoleIds, ViewChange, ViewChanges,
};

use super::*;
use crate::app::panels::Panel;

const ID: [u8; 32] = [7; 32];

fn kept_for((keep_files, keep_messages): (Retention, Retention)) -> Kept {
    Kept {
        keep_files,
        keep_messages,
    }
}

/// « discussion » goes from these durations to those, and nothing else happens.
fn shortening(before: (Retention, Retention), after: (Retention, Retention)) -> Impact {
    let change = KeepChange {
        channel_id: channel(DISCUSSION),
        before: kept_for(before),
        after: kept_for(after),
    };
    Impact {
        id: ImpactId::from_bytes(ID),
        kind: ImpactKind::Channels {
            opened: ViewChanges::default(),
            shortened: KeepChanges {
                channels: BoundedList::new(vec![change]).unwrap(),
                total: 1,
            },
            leaving: CleanupCount::default(),
        },
    }
}

/// The server answers this request by asking for an agreement to `impact`.
fn asks(harness: &mut Harness, sent: &[Command], impact: Impact) -> Vec<Command> {
    let [
        Command::Request {
            purpose: Purpose::Retention(draft, step),
            ..
        },
    ] = sent
    else {
        panic!("one change of durations expected, got {sent:?}");
    };
    let purpose = Purpose::Retention(*draft, *step);
    let refusal = RequestError::Rejected(ErrorCode::ConfirmationRequired {
        impact: Box::new(impact),
    });
    let states = &harness.states;
    let model = &mut harness.model;
    model.request_answered(A, purpose, Err(refusal), states)
}

/// Durations of messages chosen, shown, then confirmed.
fn confirmed(harness: &mut Harness, duration: Retention) -> Vec<Command> {
    let commands = keep_messages(harness, duration);
    preview(harness, &commands, (Forever, duration));
    let commands = confirm(harness);
    assert_eq!(sent(&commands), messages(duration), "without an agreement");
    commands
}

/// What was shown is confirmed: the same request leaves again, with the
/// identifier given, and nothing is said.
#[test]
fn what_was_shown_is_agreed_to() {
    let mut harness = kept(Forever, Forever);
    let commands = confirmed(&mut harness, Days7);
    let impact = shortening((Forever, Forever), (Forever, Days7));
    let commands = asks(&mut harness, &commands, impact.clone());
    let request = SettingsRequest::SetSetting {
        scope: SettingsScope::Channel {
            channel_id: channel(DISCUSSION),
        },
        value: SettingValue::KeepMessages {
            keep_messages: Days7,
        },
        confirmed: Some(impact.id),
    };
    assert_eq!(sent(&commands), Some(ClientMessage::Settings(request)));
    assert_eq!(panel(&harness).error, None);
    assert_eq!(shown(&harness).1, "7 jours");
    // Asked a second time, it is a refusal, and the durations go back.
    assert!(asks(&mut harness, &commands, impact).is_empty());
    assert!(panel(&harness).error.is_some());
    assert_eq!(shown(&harness).1, "toujours");
}

/// Anything else than what was shown is never agreed to: other durations,
/// another channel too, a channel that opens, or nothing shown at all.
#[test]
fn what_was_not_shown_is_a_refusal() {
    let usual = || shortening((Forever, Forever), (Forever, Days7));
    let edited = |edit: fn(&mut ViewChanges, &mut KeepChanges)| {
        let mut impact = usual();
        let ImpactKind::Channels {
            opened, shortened, ..
        } = &mut impact.kind
        else {
            panic!("channels");
        };
        edit(opened, shortened);
        impact
    };
    let opens = |opened: &mut ViewChanges, _: &mut KeepChanges| {
        let change = ViewChange {
            channel_id: channel(ANNONCES),
            before: RoleIds::default(),
            after: RoleIds::default(),
        };
        opened.channels = BoundedList::new(vec![change]).unwrap();
        opened.total = 1;
    };
    for impact in [
        shortening((Days90, Forever), (Days30, Days7)),
        edited(|_, shortened| shortened.total = 2),
        edited(opens),
    ] {
        let mut harness = kept(Forever, Forever);
        let commands = confirmed(&mut harness, Days7);
        assert!(asks(&mut harness, &commands, impact).is_empty());
        let error = panel(&harness).error.expect("said");
        assert!(error.contains("confirmé"), "{error}");
        assert_eq!(shown(&harness).1, "toujours");
    }
    // Longer for what was known here, shorter for the server by now.
    let mut harness = kept(Forever, Days7);
    let commands = keep_messages(&mut harness, Days30);
    let impact = shortening((Forever, Days365), (Forever, Days30));
    assert!(asks(&mut harness, &commands, impact).is_empty());
    assert!(panel(&harness).error.is_some());
}

/// Until the server answered for good, another choice for the channel is not
/// sent: the agreement could not be told from what was chosen since. After, it
/// is a choice like the others.
#[test]
fn nothing_else_is_chosen_until_the_agreement_is_settled() {
    let mut harness = kept(Forever, Forever);
    let commands = confirmed(&mut harness, Days7);
    let waits = |harness: &mut Harness| {
        assert!(keep_messages(harness, Days30).is_empty());
        let error = panel(harness).error.expect("said");
        assert!(error.contains("en cours"), "{error}");
        assert_eq!(shown(harness).1, "7 jours");
    };
    waits(&mut harness);
    let impact = shortening((Forever, Forever), (Forever, Days7));
    let commands = asks(&mut harness, &commands, impact);
    assert_eq!(commands.len(), 1, "the durations confirmed");
    waits(&mut harness);
    let [Command::Request { purpose, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    let (states, model) = (&harness.states, &mut harness.model);
    let answered = model.request_answered(A, purpose.clone(), Ok(()), states);
    assert!(answered.is_empty());
    let commands = keep_messages(&mut harness, Days30);
    assert_eq!(sent(&commands), messages(Days30));
}

/// The menu closed then opened again meanwhile, and another duration chosen
/// there: the one confirmed before is no longer the last, and is not applied.
#[test]
fn durations_replaced_since_are_not_agreed_to() {
    let mut harness = kept(Forever, Forever);
    let commands = confirmed(&mut harness, Days7);
    let Some(Panel::Admin(panel)) = harness.model.panel.as_mut() else {
        panic!("the admin menu");
    };
    panel.storage.retention_sent.clear();
    panel.storage.retention_confirmed = None;
    let chosen = keep_messages(&mut harness, Days30);
    preview(&mut harness, &chosen, (Forever, Days30));
    confirm(&mut harness);
    let impact = shortening((Forever, Forever), (Forever, Days7));
    assert!(asks(&mut harness, &commands, impact).is_empty());
    assert_eq!(shown(&harness).1, "30 jours");
}
