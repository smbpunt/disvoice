//! How long a channel keeps its files and its messages (F258, F614), chosen in
//! its settings: a longer duration is applied at once; the server asks about a
//! shorter one, in the window of every other change, with what it deletes.
//! What is shown is always what the server has; nothing undoes a choice just
//! sent, nor one of another admin.

use disvoice_protocol::{
    ChannelInfo, CleanupCount, ClientMessage, ErrorCode, Retention, SettingValue, SettingsRequest,
    SettingsScope,
};

use super::admin_agreement::{agree, agreement, asks, change, question, refused, shortening};
use super::admin_channels::{
    act, files_kept, layout, messages_kept, of_channel, open_settings, settings,
};
use super::admin_page_escape::{page, to_another_tab_and_back};
use super::storage::{applied_files, panel, read_tab, show_files, storage};
use super::{ANNONCES, DISCUSSION, Harness, channel};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminChannelIntent, AdminIntent, AdminTab, Intent, StorageIntent};
use crate::i18n::StorageAction;
use crate::servers::RequestError;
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
    harness.intent(act(files_kept(DISCUSSION, duration)))
}

fn keep_messages(harness: &mut Harness, duration: Retention) -> Vec<Command> {
    harness.intent(act(messages_kept(DISCUSSION, duration)))
}

/// The channel keeps its files so long, as its own duration.
fn files(keep_files: Retention) -> ClientMessage {
    request(SettingValue::KeepFiles { keep_files })
}

/// The channel keeps its messages so long, as its own duration.
fn messages(keep_messages: Retention) -> ClientMessage {
    request(SettingValue::KeepMessages { keep_messages })
}

fn request(value: SettingValue) -> ClientMessage {
    let channel_id = channel(DISCUSSION);
    let scope = SettingsScope::Channel { channel_id };
    ClientMessage::Settings(SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    })
}

/// The only request of these commands, without an agreement.
fn sent(commands: &[Command]) -> ClientMessage {
    assert_eq!(commands.len(), 1, "{commands:?}");
    change(commands).0
}

/// The durations the two dropdowns show.
fn shown(harness: &Harness) -> (String, String) {
    let view = settings(harness);
    (view.keep_files.value, view.keep_messages.value)
}

/// Messages kept so long instead of forever, which the server asks about: the
/// number of what it would do.
fn asked_for(harness: &mut Harness, duration: Retention) -> disvoice_protocol::Impact {
    let commands = keep_messages(harness, duration);
    assert_eq!(sent(&commands), messages(duration));
    let change = (DISCUSSION, (Forever, Forever), (Forever, duration));
    let leaving = CleanupCount {
        messages: 85,
        ..CleanupCount::default()
    };
    let impact = shortening(1, &[change], leaving);
    asks(harness, &commands, impact.clone());
    impact
}

/// F258: longer, it is applied at once, the other duration not sent, from the
/// dropdown; there is nothing to confirm. The current one sends nothing.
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
        [
            "Comme la catégorie (toujours)",
            "toujours",
            "7 jours",
            "30 jours",
            "90 jours",
            "365 jours"
        ]
    );
    assert!(harness.choose(&list, "7 jours").is_empty());
    let commands = harness.choose(&list, "toujours");
    assert_eq!(sent(&commands), messages(Forever));
    assert!(question(&harness).is_none());
    let list = settings(&harness).keep_files;
    assert_eq!(list.title, "Fichiers gardés");
    let commands = harness.choose(&list, "365 jours");
    assert_eq!(sent(&commands), files(Days365));
}

/// F258, F614: shorter, the window says first what it deletes at once; the
/// dropdown shows it only once the server has it.
#[test]
fn a_shorter_duration_is_shown_first() {
    let mut harness = kept(Forever, Forever);
    let impact = asked_for(&mut harness, Days30);
    let window = question(&harness).expect("a window");
    assert_eq!(window.title, "« discussion » sera gardé moins longtemps");
    let part = &window.channels[0];
    assert_eq!(part.rows[0].before, "Aujourd'hui : messages toujours");
    assert_eq!(part.rows[0].after, "Ensuite : messages 30 jours");
    assert_eq!(
        part.leaving.as_deref(),
        Some("Supprimé tout de suite, environ : 85 messages.")
    );
    assert_eq!(panel(&harness).removal, None, "in the window only");
    assert_eq!(shown(&harness).1, "toujours", "not applied yet");
    let agreed = agree(&mut harness, &impact);
    assert_eq!(agreement(&change(&agreed).0), Some(impact.id));
    assert!(question(&harness).is_none());
    assert_eq!(shown(&harness).1, "toujours", "nor here");
    now_keeps(&mut harness, Forever, Days30);
    assert_eq!(shown(&harness).1, "30 jours");
}

/// Two choices before the server has shown the first one, the same channel or
/// not: each is sent alone, none undoes another.
#[test]
fn a_second_choice_keeps_the_first_one() {
    let mut harness = kept(Days7, Days7);
    assert_eq!(sent(&keep_files(&mut harness, Days30)), files(Days30));
    assert_eq!(sent(&keep_messages(&mut harness, Days90)), messages(Days90));
    let other = files_kept(ANNONCES, Days365);
    assert_eq!(harness.intent(act(other)).len(), 1);
    now_keeps(&mut harness, Days30, Days7);
    assert_eq!(shown(&harness), ("30 jours".into(), "7 jours".into()));
    now_keeps(&mut harness, Days30, Days90);
    assert_eq!(shown(&harness), ("30 jours".into(), "90 jours".into()));
    // A change of another admin is shown.
    now_keeps(&mut harness, Days365, Days90);
    assert_eq!(shown(&harness), ("365 jours".into(), "90 jours".into()));
}

/// A refusal is said, and the duration shown is still that of the server; so
/// it is after an agreement.
#[test]
fn a_refused_duration_goes_back() {
    let mut harness = kept(Forever, Days30);
    let commands = keep_messages(&mut harness, Days365);
    refused(&mut harness, &commands, ErrorCode::Forbidden);
    assert_eq!(shown(&harness).1, "30 jours");
    let error = panel(&harness).error.expect("said");
    assert!(error.starts_with("Durée de garde : "), "{error}");

    let mut harness = kept(Forever, Forever);
    let impact = asked_for(&mut harness, Days7);
    let agreed = agree(&mut harness, &impact);
    refused(&mut harness, &agreed, ErrorCode::Forbidden);
    assert!(panel(&harness).error.is_some() && question(&harness).is_none());
    assert_eq!(shown(&harness).1, "toujours");
}

/// « Annuler » gives up the change alone, the field of a new category open or
/// not.
#[test]
fn its_cancel_gives_up_what_is_shown() {
    let mut harness = kept(Forever, Forever);
    harness.intent(act(AdminChannelIntent::NewCategory));
    asked_for(&mut harness, Days7);
    harness.intent(Intent::Cancel);
    assert!(question(&harness).is_none());
    assert_eq!(shown(&harness).1, "toujours");
    assert!(panel(&harness).channels.new_category.is_some());
}

/// While a cleanup is applied, a shorter duration is asked about all the same:
/// neither takes the place of the other.
#[test]
fn a_shorter_duration_beside_a_cleanup() {
    let mut harness = read_tab();
    show_files(&mut harness, 2);
    let commands = harness.intent(storage(StorageIntent::Confirm));
    applied_files(&commands);
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    open_settings(&mut harness, DISCUSSION);
    let impact = asked_for(&mut harness, Days7);
    assert!(question(&harness).is_some());
    assert!(panel(&harness).removal.is_some(), "still applied");
    assert_eq!(agree(&mut harness, &impact).len(), 1);
    assert!(panel(&harness).removal.is_some());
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

/// Another admin changes the other duration while the window is open: "yes"
/// sends the one chosen alone, so that nothing of theirs is undone, and the
/// server asks again with what is true by then.
#[test]
fn a_change_of_another_admin_is_not_undone() {
    let mut harness = kept(Forever, Forever);
    let impact = asked_for(&mut harness, Days7);
    now_keeps(&mut harness, Days30, Forever);
    let agreed = agree(&mut harness, &impact);
    let value = SettingValue::KeepMessages {
        keep_messages: Days7,
    };
    let (message, _) = change(&agreed);
    let ClientMessage::Settings(SettingsRequest::SetSetting { value: sent, .. }) = &message else {
        panic!("one value expected, got {message:?}");
    };
    assert_eq!(*sent, value);
    let after = (DISCUSSION, (Days30, Forever), (Days30, Days7));
    let again = shortening(2, &[after], CleanupCount::default());
    asks(&mut harness, &agreed, again);
    assert_eq!(question(&harness).expect("asked again").lines.len(), 1);
    assert_eq!(shown(&harness), ("30 jours".into(), "toujours".into()));
}

/// The settings closed, another channel, another tab: nothing of it answers
/// under the window. The channel deleted, the server says so.
#[test]
fn nothing_else_answers_under_the_window() {
    let mut harness = kept(Forever, Forever);
    let impact = asked_for(&mut harness, Days7);
    assert!(keep_messages(&mut harness, Days30).is_empty());
    harness.intent(act(AdminChannelIntent::CloseSettings));
    harness.intent(act(AdminChannelIntent::OpenSettings(of_channel(ANNONCES))));
    to_another_tab_and_back(&mut harness);
    assert_eq!(settings(&harness).scope, of_channel(DISCUSSION));
    assert!(question(&harness).is_some());
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.id != channel(DISCUSSION));
    });
    let agreed = agree(&mut harness, &impact);
    refused(&mut harness, &agreed, ErrorCode::NotFound);
    assert!(panel(&harness).error.is_some());
}
