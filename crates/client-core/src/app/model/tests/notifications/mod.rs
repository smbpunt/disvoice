//! Notifications in the model (F341 to F349, F354, F360): what a message
//! received live gives; the levels and their menu, the badges without the
//! places set to "Nothing" ([`levels`]); the click and the
//! "Notifications" tab ([`tab`]).

mod levels;
mod tab;

use crate::state::Role;
use disvoice_protocol::{
    History, MentionSet, MentionedUsers, MessageBody, MessageContent, PinnedMessages, ServerMessage,
};

use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, message, user};
use crate::app::command::{Command, NotifyCommand};
use crate::app::intent::{DesktopIntent, Intent, LevelTarget, NotifyIntent, SettingsTab};
use crate::app::view::{ModalView, NotificationsView, SettingsView};
use crate::audio::CueKind;
use crate::desktop::SystemNotification;
use crate::notify::{Level, NotificationPrefs, Target};
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);
const ADDRESS: &str = "serveur1.example.org:7443";

/// The "Notifications" tab, the settings page left open.
pub(super) fn tab(harness: &mut Harness) -> NotificationsView {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Notifications));
    shown_tab(harness)
}

fn shown_tab(harness: &Harness) -> NotificationsView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Notifications(view) => *view,
            other => panic!("notifications tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

/// "Un" connected and displayed on "annonces", the window behind.
fn behind() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    harness
}

/// Bob's message `id` in `place`, saying `body`, with `mentions`.
fn said(id: u64, place: u64, body: &str, mentions: MentionSet) -> ServerMessage {
    let mut message = message(id, place, BOB);
    message.content = MessageContent::text(MessageBody::new(body).unwrap());
    message.mentions = mentions;
    ServerMessage::MessageCreated { message }
}

fn naming_me() -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    }
}

fn shown(commands: &[Command]) -> Vec<SystemNotification> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Notify(NotifyCommand::Show(notification)) => Some(notification.clone()),
            _ => None,
        })
        .collect()
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

fn saved(commands: &[Command]) -> Option<NotificationPrefs> {
    commands.iter().find_map(|command| match command {
        Command::SaveNotifications(prefs) => Some(prefs.clone()),
        _ => None,
    })
}

/// Sets `level` on `target` of the displayed server, through its menu.
fn set_level(harness: &mut Harness, target: LevelTarget, level: Level) -> Vec<Command> {
    harness.intent(Intent::Notify(NotifyIntent::OpenMenu(target)));
    let menu = harness.server_view().level_menu.expect("menu open");
    let option = menu
        .options
        .into_iter()
        .find(|option| option.intent == Intent::Notify(NotifyIntent::SetLevel(target, level)))
        .expect("the level");
    harness.intent(option.intent)
}

/// F341, F345: a mention, the window behind, gives one notification:
/// author, place, preview, and the key of the place; and the sound.
#[test]
fn a_mention_behind_the_window_notifies_once() {
    let mut harness = behind();
    let commands = harness.message(SERVER, said(40, DISCUSSION, "salut @alice", naming_me()));
    let notifications = shown(&commands);
    assert_eq!(notifications.len(), 1, "at most one notification");
    let notification = &notifications[0];
    assert_eq!(notification.title, "bob");
    assert_eq!(notification.subtitle, "Un · #discussion");
    assert_eq!(notification.body, "salut @alice");
    let target = Target::of_key(&notification.key).expect("our key");
    assert_eq!(target.address, ADDRESS);
    assert_eq!(target.place, channel(DISCUSSION));
    assert_eq!(cues(&commands), [CueKind::Mention]);
}

/// F344, F115: the window in front on the place displayed: neither
/// notification nor sound; another place of the same window: both.
#[test]
fn the_place_in_front_stays_silent() {
    let mut harness = behind();
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(true)));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let here = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert!(shown(&here).is_empty());
    assert!(cues(&here).is_empty());
    let elsewhere = harness.message(SERVER, said(41, ANNONCES, "@alice", naming_me()));
    assert_eq!(shown(&elsewhere).len(), 1);
    assert_eq!(cues(&elsewhere), [CueKind::Mention]);
}

/// F341: my own message, a message of the history: nothing.
#[test]
fn my_message_and_the_history_give_nothing() {
    let mut harness = behind();
    let mut mine = message(40, DISCUSSION, ME);
    mine.mentions = MentionSet::Everyone;
    let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: mine });
    assert!(shown(&commands).is_empty());
    assert!(cues(&commands).is_empty());
    let mut old = message(41, DISCUSSION, BOB);
    old.mentions = naming_me();
    let history = harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(DISCUSSION),
            messages: vec![old],
            older: disvoice_protocol::HistoryState::Complete,
            newer: disvoice_protocol::HistoryState::Complete,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    assert!(shown(&history).is_empty());
    assert!(cues(&history).is_empty());
}

/// F345: "Hide the preview" gives « Nouveau message »; a long text is
/// cut at 100 characters, a spoiler masked, a file without text named.
#[test]
fn the_preview_follows_f345() {
    let mut harness = behind();
    let long = format!("@alice {}", "a".repeat(200));
    let body = |commands: &[Command]| shown(commands)[0].body.clone();
    let cut = body(&harness.message(SERVER, said(40, DISCUSSION, &long, naming_me())));
    assert_eq!(cut.chars().count(), 100);
    assert!(cut.ends_with('…'));
    let spoiler = body(&harness.message(
        SERVER,
        said(41, DISCUSSION, "@alice ||il meurt||", naming_me()),
    ));
    assert!(!spoiler.contains("meurt"), "{spoiler}");
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Notifications));
    harness.intent(Intent::Notify(NotifyIntent::TogglePreview));
    harness.intent(Intent::Cancel);
    let hidden = body(&harness.message(SERVER, said(42, DISCUSSION, "@alice secret", naming_me())));
    assert_eq!(hidden, "Nouveau message");
}

/// F291, F344: "Do not disturb": no notification, no sound.
#[test]
fn do_not_disturb_silences_everything() {
    let mut harness = behind();
    harness.model.presence.chosen = disvoice_protocol::Status::DoNotDisturb;
    let commands = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert!(shown(&commands).is_empty());
    assert!(cues(&commands).is_empty());
}

/// F335, F344: a member I blocked who mentions me in a channel warns as
/// before; the block counts in a conversation only.
#[test]
fn a_blocked_member_still_warns_in_a_channel() {
    let mut harness = behind();
    let mut welcome = super::welcome("Un", Role::Member);
    welcome.blocked = disvoice_protocol::BlockedIds::new(vec![user(BOB)]).unwrap();
    harness
        .states
        .servers
        .insert(SERVER, crate::state::ServerState::from_welcome(&welcome));
    let commands = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert_eq!(shown(&commands).len(), 1);
    assert_eq!(cues(&commands), [CueKind::Mention]);
}
