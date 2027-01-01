//! How long a channel keeps its files and its messages (F258), chosen in its
//! settings: a longer duration applied at once, a shorter one shown with what
//! it removes, then confirmed; nothing undoes a choice just sent, nor one of
//! another admin.

use disvoice_protocol::{
    ChannelInfo, CleanupTarget, ClientMessage, ErrorCode, FileRequest, MessageId, Retention,
    ServerMessage, SettingValue, SettingsRequest, SettingsScope,
};

mod agreement;

use super::admin_channels::{act, layout, open_settings, settings};
use super::admin_page_escape::{page, to_another_tab_and_back};
use super::storage::{A, asked, panel, plan, read_tab, reply, sent, show_files, storage};
use super::{ANNONCES, DISCUSSION, Harness, channel, welcome};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminChannelIntent, AdminIntent, AdminTab, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::app::panels::storage::{RetentionDraft, RetentionStep};
use crate::i18n::StorageAction;
use crate::servers::{RequestError, ServerEventKind};
use crate::state::ServerState;
use Retention::{Days7, Days30, Days90, Days365, Forever};

/// The settings of "discussion", which keeps its files and its messages so
/// long.
fn kept(files: Retention, messages: Retention) -> Harness {
    let mut harness = page(AdminTab::Channels);
    now_keeps(&mut harness, files, messages);
    open_settings(&mut harness, DISCUSSION);
    harness
}

/// The server says how long "discussion" now keeps them.
fn now_keeps(harness: &mut Harness, files: Retention, messages: Retention) {
    layout(harness, |_, channels| {
        let is_it = |info: &&mut ChannelInfo| info.id == channel(DISCUSSION);
        let info = channels.iter_mut().find(is_it).unwrap();
        (info.keep_files, info.keep_messages) = (files, messages);
    });
}

fn keep_files(harness: &mut Harness, duration: Retention) -> Vec<Command> {
    harness.intent(storage(StorageIntent::KeepFiles(
        channel(DISCUSSION),
        duration,
    )))
}

fn keep_messages(harness: &mut Harness, duration: Retention) -> Vec<Command> {
    harness.intent(storage(StorageIntent::KeepMessages(
        channel(DISCUSSION),
        duration,
    )))
}

fn target(keep_files: Retention, keep_messages: Retention) -> CleanupTarget {
    CleanupTarget::Retention {
        channel_id: channel(DISCUSSION),
        keep_files,
        keep_messages,
    }
}

/// The channel keeps its files so long, as its own duration.
fn files(keep_files: Retention) -> Option<ClientMessage> {
    request(SettingValue::KeepFiles { keep_files })
}

/// The channel keeps its messages so long, as its own duration.
fn messages(keep_messages: Retention) -> Option<ClientMessage> {
    request(SettingValue::KeepMessages { keep_messages })
}

fn request(value: SettingValue) -> Option<ClientMessage> {
    let channel_id = channel(DISCUSSION);
    let scope = SettingsScope::Channel { channel_id };
    Some(ClientMessage::Settings(SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    }))
}

fn draft(keep_files: Retention, keep_messages: Retention) -> RetentionDraft {
    RetentionDraft {
        channel: channel(DISCUSSION),
        keep_files,
        keep_messages,
    }
}

/// The server refuses these durations of "discussion".
fn refuse(harness: &mut Harness, (keep_files, keep_messages): (Retention, Retention)) {
    let draft = draft(keep_files, keep_messages);
    let purpose = Purpose::Retention(draft, RetentionStep::Chosen);
    let refusal = RequestError::Rejected(ErrorCode::Forbidden);
    harness.model.request_failed(A, purpose, &refusal);
}

/// The preview asked for, and nothing else, is answered.
fn preview(harness: &mut Harness, commands: &[Command], durations: (Retention, Retention)) {
    assert_eq!(sent(commands), None);
    let target = target(durations.0, durations.1);
    let number = match asked(commands) {
        Some((
            ClientMessage::Files(FileRequest::PlanCleanup { target: asked }),
            StorageAsk::Preview(number),
        )) if asked == target => number,
        other => panic!("a preview of {target:?} expected, got {other:?}"),
    };
    reply(harness, StorageAsk::Preview(number), plan(target, 85));
}

/// The durations the two dropdowns show.
fn shown(harness: &Harness) -> (String, String) {
    let view = settings(harness);
    (view.keep_files.value, view.keep_messages.value)
}

fn confirm(harness: &mut Harness) -> Vec<Command> {
    harness.intent(storage(StorageIntent::Confirm))
}

/// F258: longer, it is applied at once, the other duration not sent, from the
/// dropdown; there is nothing to confirm.
#[test]
fn a_longer_duration_is_applied_at_once() {
    let mut harness = kept(Days30, Days7);
    let list = settings(&harness).keep_messages;
    assert_eq!(
        (list.title.as_str(), list.value.as_str()),
        ("Messages gardés", "7 jours")
    );
    let labels: Vec<&str> = list.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        ["toujours", "7 jours", "30 jours", "90 jours", "365 jours"]
    );
    let commands = harness.choose(&list, "toujours");
    assert_eq!(sent(&commands), messages(Forever));
    assert_eq!(asked(&commands), None);
    assert!(settings(&harness).removal.is_none());
    let list = settings(&harness).keep_files;
    assert_eq!(list.title, "Fichiers gardés");
    let commands = harness.choose(&list, "365 jours");
    assert_eq!(sent(&commands), files(Days365));
}

/// F258: shorter, it shows first what it removes at once, in the settings of
/// the channel, and leaves once confirmed.
#[test]
fn a_shorter_duration_is_shown_first() {
    let mut harness = kept(Forever, Forever);
    let commands = keep_messages(&mut harness, Days30);
    preview(&mut harness, &commands, (Forever, Days30));
    let text = settings(&harness).removal.expect("shown").text;
    assert!(
        text.starts_with("Garder les fichiers toujours et les messages 30 jours dans #discussion"),
        "{text}"
    );
    assert_eq!(panel(&harness).removal, None, "in the settings only");
    assert_eq!(shown(&harness).1, "toujours", "not applied yet");
    assert_eq!(sent(&confirm(&mut harness)), messages(Days30));
    assert!(settings(&harness).removal.is_none());
    assert_eq!(shown(&harness).1, "30 jours");
    now_keeps(&mut harness, Forever, Days30);
    assert_eq!(shown(&harness).1, "30 jours");
}

/// F258: the same duration sends nothing, and gives up the shorter one shown;
/// a longer one too.
#[test]
fn another_choice_gives_up_what_is_shown() {
    for (back, leaves) in [(Days90, None), (Days365, messages(Days365))] {
        let mut harness = kept(Forever, Days90);
        let commands = keep_messages(&mut harness, Days7);
        preview(&mut harness, &commands, (Forever, Days7));
        assert_eq!(sent(&keep_messages(&mut harness, back)), leaves);
        assert!(settings(&harness).removal.is_none());
        assert!(confirm(&mut harness).is_empty());
    }
}

/// Two choices before the server has shown the first one: the second does not
/// undo it.
#[test]
fn a_second_choice_keeps_the_first_one() {
    let mut harness = kept(Days7, Days7);
    assert_eq!(sent(&keep_files(&mut harness, Days30)), files(Days30));
    assert_eq!(sent(&keep_messages(&mut harness, Days90)), messages(Days90));
    assert_eq!(shown(&harness), ("30 jours".into(), "90 jours".into()));
    now_keeps(&mut harness, Days30, Days7);
    assert_eq!(shown(&harness), ("30 jours".into(), "90 jours".into()));
    now_keeps(&mut harness, Days30, Days90);
    // Nothing is awaited any more: a change of another admin is shown.
    now_keeps(&mut harness, Days365, Days90);
    assert_eq!(shown(&harness), ("365 jours".into(), "90 jours".into()));
}

/// A refusal is said and the durations of the server are back; so is a cut
/// before the answer.
#[test]
fn a_refused_duration_goes_back() {
    let mut harness = kept(Forever, Days30);
    keep_messages(&mut harness, Days365);
    assert_eq!(shown(&harness).1, "365 jours");
    refuse(&mut harness, (Forever, Days365));
    assert_eq!(shown(&harness).1, "30 jours");
    let error = panel(&harness).error.expect("said");
    assert!(error.starts_with("Rétention impossible"), "{error}");

    keep_messages(&mut harness, Days365);
    let mut state = ServerState::from_welcome(&welcome("Alpha", crate::state::Role::Admin));
    state.apply(&ServerMessage::LayoutChanged {
        categories: harness.states.servers[&A].categories().to_vec(),
        channels: harness.states.servers[&A].channels().to_vec(),
    });
    harness.states.servers.insert(A, state);
    harness.event(A, ServerEventKind::Synchronized);
    assert_eq!(shown(&harness).1, "30 jours");
}

/// Refused, durations take with them the shorter ones counted from them; those
/// sent since are still awaited.
#[test]
fn a_refusal_gives_up_only_what_it_refused() {
    let mut harness = kept(Days30, Days30);
    keep_files(&mut harness, Days90);
    let commands = keep_messages(&mut harness, Days7);
    preview(&mut harness, &commands, (Days90, Days7));
    refuse(&mut harness, (Days90, Days30));
    assert!(settings(&harness).removal.is_none());
    assert!(confirm(&mut harness).is_empty());
    assert_eq!(shown(&harness), ("30 jours".into(), "30 jours".into()));

    keep_files(&mut harness, Days90);
    keep_files(&mut harness, Days365);
    refuse(&mut harness, (Days90, Days30));
    assert_eq!(shown(&harness).0, "365 jours");
}

/// Durations sent for another channel meanwhile do not make those of the first
/// one forgotten.
#[test]
fn each_channel_awaits_its_own_durations() {
    let mut harness = kept(Days30, Days7);
    keep_files(&mut harness, Forever);
    let other = StorageIntent::KeepFiles(channel(ANNONCES), Days365);
    harness.intent(storage(other));
    let other = StorageIntent::KeepFiles(channel(ANNONCES), Forever);
    harness.intent(storage(other));
    let commands = keep_messages(&mut harness, Days30);
    assert_eq!(sent(&commands), messages(Days30));
}

/// « Annuler » beside what is shown gives it up alone, the field of a new
/// category open or not.
#[test]
fn its_cancel_gives_up_what_is_shown() {
    let mut harness = kept(Forever, Forever);
    harness.intent(act(AdminChannelIntent::NewCategory));
    let commands = keep_messages(&mut harness, Days7);
    preview(&mut harness, &commands, (Forever, Days7));
    harness.intent(storage(StorageIntent::GiveUp));
    assert!(settings(&harness).removal.is_none());
    assert!(panel(&harness).channels.new_category.is_some());
}

/// While a cleanup is applied, a shorter duration cannot be shown: it is said;
/// a longer one leaves.
#[test]
fn a_shorter_duration_waits_for_the_cleanup() {
    let mut harness = read_tab();
    show_files(&mut harness, 2);
    assert_eq!(confirm(&mut harness).len(), 1, "applied");
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    now_keeps(&mut harness, Days90, Days90);
    open_settings(&mut harness, DISCUSSION);
    assert!(keep_messages(&mut harness, Days7).is_empty());
    assert_eq!(
        panel(&harness).error.as_deref(),
        Some("Une suppression est en cours : réessayez une fois terminée.")
    );
    let commands = keep_messages(&mut harness, Days365);
    assert_eq!(sent(&commands), messages(Days365));
    assert_eq!(panel(&harness).error, None);
}

/// The refusal of a request of another server is not said in this
/// server's menu: it goes to the notice bar.
#[test]
fn a_refusal_of_another_server_stays_out_of_the_menu() {
    let mut harness = kept(Forever, Forever);
    harness.model.request_failed(
        crate::servers::ServerId(2),
        Purpose::Storage(StorageAction::Limits),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    assert_eq!(panel(&harness).error, None);
    assert!(harness.view().notice.is_some());
}

/// A message pinned or unpinned in the channel outdates what is shown, asked
/// again instead of confirmed.
#[test]
fn what_is_shown_follows_the_pins() {
    let mut harness = kept(Forever, Forever);
    let commands = keep_messages(&mut harness, Days7);
    preview(&mut harness, &commands, (Forever, Days7));
    let pinned = ServerMessage::MessagePinned {
        channel_id: channel(DISCUSSION),
        message_id: MessageId::new(1).unwrap(),
    };
    harness.message(A, pinned);
    let commands = confirm(&mut harness);
    preview(&mut harness, &commands, (Forever, Days7));
}

/// Another admin changes the other duration while a shorter one is shown:
/// confirming would undo it, so it is no longer shown. A change elsewhere
/// leaves it.
#[test]
fn a_change_of_another_admin_is_not_undone() {
    let mut harness = kept(Forever, Forever);
    let commands = keep_messages(&mut harness, Days7);
    preview(&mut harness, &commands, (Forever, Days7));
    layout(&mut harness, |categories, _| categories.reverse());
    assert!(settings(&harness).removal.is_some());
    now_keeps(&mut harness, Days30, Forever);
    assert!(settings(&harness).removal.is_none());
    assert!(confirm(&mut harness).is_empty());
}

/// The settings closed, another channel, another tab or the channel deleted:
/// what was shown is given up with them.
#[test]
fn what_is_shown_leaves_with_the_settings() {
    let leaves: [fn(&mut Harness); 4] = [
        |harness| {
            harness.intent(act(AdminChannelIntent::CloseSettings));
        },
        |harness| {
            open_settings(harness, ANNONCES);
        },
        to_another_tab_and_back,
        |harness| {
            layout(harness, |_, channels| {
                channels.retain(|info| info.id != channel(DISCUSSION));
            });
        },
    ];
    for leave in leaves {
        let mut harness = kept(Forever, Forever);
        let commands = keep_messages(&mut harness, Days7);
        preview(&mut harness, &commands, (Forever, Days7));
        leave(&mut harness);
        assert!(confirm(&mut harness).is_empty());
        assert_eq!(panel(&harness).removal, None);
    }
}
