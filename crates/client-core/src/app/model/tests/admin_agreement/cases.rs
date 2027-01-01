//! Each change that asks first (F609), from what sends it in the page; those of
//! a category or of the server, which have no screen yet (T276), from the
//! request itself.

use disvoice_protocol::{
    CategoryId, ChannelAction, RoleRequest, ServerRight, SettingKey, SettingValue, SettingsRequest,
    SettingsScope,
};

use super::super::admin_channels::{act, layout};
use super::super::admin_page_escape::page;
use super::super::admin_roles::{HELPER, MEMBER, MODERATOR, chain, told};
use super::super::{ANNONCES, BOB, DISCUSSION, SALON, open_card};
use super::*;
use crate::app::intent::{
    AdminChannelIntent, AdminRoleIntent, AdminTab, AdminTarget, Arrow, PlaceSpot,
};
use crate::app::model::admin::command;
use crate::i18n::AdminAction;
use crate::servers::{ServerEventKind, ServerId};
use crate::state::Role;
use crate::state::role::fixtures::{self as rights, giving};
use Retention::{Days7, Days30, Forever};

const JEUX: u64 = 1;

fn category(id: u64) -> AdminTarget {
    AdminTarget::Category(CategoryId::new(id).unwrap())
}

fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

/// The page, with « Aide », « Modérateur » and « Membre ».
fn admin_page() -> Harness {
    let mut harness = page(AdminTab::Channels);
    harness.message(A, told(&chain()));
    harness
}

fn settings(request: SettingsRequest) -> Vec<Command> {
    let message = ClientMessage::Settings(request);
    vec![command(A, (message, AdminAction::Retention))]
}

fn seen_by_members(scope: SettingsScope) -> Vec<Command> {
    settings(SettingsRequest::SetSetting {
        scope,
        value: SettingValue::Allowed {
            action: ChannelAction::View,
            roles: roles(&[MEMBER]),
        },
        confirmed: None,
    })
}

/// What sends each change.
type Sender = fn(&mut Harness) -> Vec<Command>;

/// Each change that may open a channel or keep it for less time, and the button
/// that says yes to it.
const CHANGES: [(&str, Sender, &str); 9] = [
    ("into another category", into_another_category, "Déplacer"),
    ("out of its category", out_of_its_category, "Déplacer"),
    ("category deleted", category_deleted, "Supprimer"),
    ("view of a category", view_of_a_category, "Confirmer"),
    ("view of the server", view_of_the_server, "Confirmer"),
    ("one value given back", value_given_back, "Confirmer"),
    ("all given back", all_given_back, "Confirmer"),
    ("parent of a role", parent_changed, "Confirmer"),
    ("kept for less time", kept_for_less_time, "Confirmer"),
];

fn into_another_category(harness: &mut Harness) -> Vec<Command> {
    let moved = AdminTarget::Channel(channel(ANNONCES));
    let spot = PlaceSpot::After(category(JEUX));
    harness.intent(act(AdminChannelIntent::Drop(moved, spot)))
}

fn out_of_its_category(harness: &mut Harness) -> Vec<Command> {
    let moved = AdminTarget::Channel(channel(SALON));
    harness.intent(act(AdminChannelIntent::Drop(moved, PlaceSpot::First)))
}

fn category_deleted(harness: &mut Harness) -> Vec<Command> {
    harness.intent(act(AdminChannelIntent::Delete(category(JEUX))))
}

fn view_of_a_category(_: &mut Harness) -> Vec<Command> {
    let category_id = CategoryId::new(JEUX).unwrap();
    seen_by_members(SettingsScope::Category { category_id })
}

fn view_of_the_server(_: &mut Harness) -> Vec<Command> {
    seen_by_members(SettingsScope::Server)
}

fn value_given_back(_: &mut Harness) -> Vec<Command> {
    let channel_id = channel(DISCUSSION);
    settings(SettingsRequest::ResetSetting {
        scope: SettingsScope::Channel { channel_id },
        key: SettingKey::Allowed {
            action: ChannelAction::View,
        },
        confirmed: None,
    })
}

fn all_given_back(_: &mut Harness) -> Vec<Command> {
    let category_id = CategoryId::new(JEUX).unwrap();
    settings(SettingsRequest::ResetSettings {
        scope: SettingsScope::Category { category_id },
        confirmed: None,
    })
}

fn parent_changed(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
    let action = AdminRoleIntent::SetParent(role(HELPER), role(MEMBER));
    harness.intent(Intent::Admin(AdminIntent::Roles(action)))
}

fn role_deleted(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
    let action = AdminRoleIntent::Delete(role(HELPER));
    harness.intent(Intent::Admin(AdminIntent::Roles(action)))
}

fn kept_for_less_time(harness: &mut Harness) -> Vec<Command> {
    harness.intent(act(AdminChannelIntent::KeepChannelFiles(
        channel(DISCUSSION),
        Days7,
    )))
}

/// The same request, agreed to.
fn with(mut message: ClientMessage, agreed: &Impact) -> ClientMessage {
    let confirmed = match &mut message {
        ClientMessage::MoveChannel { confirmed, .. }
        | ClientMessage::DeleteCategory { confirmed, .. }
        | ClientMessage::Roles(
            RoleRequest::SetRoleParent { confirmed, .. }
            | RoleRequest::DeleteRole { confirmed, .. },
        )
        | ClientMessage::Settings(
            SettingsRequest::SetSetting { confirmed, .. }
            | SettingsRequest::ResetSetting { confirmed, .. }
            | SettingsRequest::ResetSettings { confirmed, .. },
        ) => confirmed,
        other => panic!("a change that may be asked about, got {other:?}"),
    };
    *confirmed = Some(agreed.id);
    message
}

/// F609, F614: every change is sent without an agreement; the server asks, and
/// the window shows what it says. Escape and a press outside send nothing;
/// "yes" sends the same request, agreed to, once.
#[test]
fn every_change_asks_in_the_same_window() {
    for (name, send, agree_label) in CHANGES {
        for give_up in [Intent::Cancel, Intent::DismissOutside] {
            let mut harness = admin_page();
            let impact = opening(1, &[(DISCUSSION, &[MODERATOR], &[MODERATOR, MEMBER])]);
            let sent = send(&mut harness);
            assert_eq!(agreement(&change(&sent).0), None, "{name}");
            assert!(asks(&mut harness, &sent, impact.clone()).is_empty());
            let shown = question(&harness).unwrap_or_else(|| panic!("{name}: no window"));
            assert_eq!(
                shown.title, "« discussion » sera visible par plus de monde",
                "{name}"
            );
            let row = &shown.channels[0].rows[0];
            assert_eq!(
                [&row.name, &row.before, &row.after],
                [
                    "discussion",
                    "Aujourd'hui : Modérateur",
                    "Ensuite : Modérateur, Membre"
                ],
                "{name}"
            );
            assert_eq!(shown.agree, agree_label, "{name}");
            assert!(shown.lines.is_empty(), "asked for the first time");
            assert!(harness.intent(give_up).is_empty(), "{name}");
            assert!(question(&harness).is_none() && panel(&harness).error.is_none());
            assert!(agree(&mut harness, &impact).is_empty(), "given up");

            let sent = send(&mut harness);
            asks(&mut harness, &sent, impact.clone());
            let agreed = agree(&mut harness, &impact);
            assert_eq!(change(&agreed).0, with(change(&sent).0, &impact), "{name}");
            assert!(question(&harness).is_none(), "{name}");
            assert!(agree(&mut harness, &impact).is_empty(), "sent once");
        }
    }
}

/// F596: a role that closes channels: how many lose it, then the channels.
#[test]
fn a_deleted_role_asks_too() {
    let mut harness = admin_page();
    let sent = role_deleted(&mut harness);
    let closed: [(u64, &[u64], &[u64]); 2] = [
        (DISCUSSION, &[HELPER], &[]),
        (SALON, &[HELPER, MEMBER], &[MEMBER]),
    ];
    let impact = deleting(1, (HELPER, 3), &closed);
    asks(&mut harness, &sent, impact.clone());
    let shown = question(&harness).expect("a window");
    assert_eq!(shown.title, "Supprimer le rôle « Aide » ?");
    assert_eq!(shown.lines, ["3 membres perdent ce rôle."]);
    let [part] = &shown.channels[..] else {
        panic!("one list expected: {shown:?}");
    };
    assert_eq!(
        part.heading.as_deref(),
        Some("2 canaux ne seront plus visibles par certains")
    );
    assert_eq!(part.rows[0].after, "Ensuite : Admin seulement");
    assert_eq!(shown.agree, "Supprimer");
    let agreed = agree(&mut harness, &impact);
    assert_eq!(change(&agreed).0, with(change(&sent).0, &impact));
}

/// F609: two admins at once: agreed to, the change would by now do something
/// else. The window comes back with what it would do, says so, and only the
/// new "yes" counts.
#[test]
fn a_state_that_changed_is_asked_again() {
    for (name, send, _) in CHANGES {
        let mut harness = admin_page();
        let first = opening(1, &[(DISCUSSION, &[MODERATOR], &[MEMBER])]);
        let sent = send(&mut harness);
        asks(&mut harness, &sent, first.clone());
        let agreed = agree(&mut harness, &first);
        let second = opening(
            2,
            &[
                (DISCUSSION, &[HELPER], &[MEMBER]),
                (SALON, &[HELPER], &[MEMBER]),
            ],
        );
        asks(&mut harness, &agreed, second.clone());
        let shown = question(&harness).unwrap_or_else(|| panic!("{name}: no window"));
        assert_eq!(shown.title, "2 canaux seront visibles par plus de monde");
        assert_eq!(
            shown.lines,
            ["Quelque chose a changé depuis : voici ce que cela ferait maintenant."]
        );
        assert_eq!(shown.channels[0].rows[0].before, "Aujourd'hui : Aide");
        assert!(agree(&mut harness, &first).is_empty(), "{name}: what was");
        let agreed = agree(&mut harness, &second);
        assert_eq!(change(&agreed).0, with(change(&sent).0, &second), "{name}");
    }
}

/// F609: asked about or given up, the channel is where it was, and the arrows
/// start again from there; also when the order changed under the window.
#[test]
fn a_move_given_up_leaves_the_row_in_place() {
    let mut harness = admin_page();
    let order = |harness: &Harness| {
        let groups = panel(harness).channels.groups.into_iter();
        let rows = groups.flat_map(|group| group.channels);
        rows.map(|row| row.name.text).collect::<Vec<_>>()
    };
    let before = order(&harness);
    let push = act(AdminChannelIntent::Push(
        AdminTarget::Channel(channel(ANNONCES)),
        Arrow::Down,
    ));
    let sent = harness.intent(push.clone());
    assert!(harness.intent(push.clone()).is_empty(), "one at a time");
    let impact = opening(1, &[(ANNONCES, &[], &[MEMBER])]);
    asks(&mut harness, &sent, impact.clone());
    assert_eq!(order(&harness), before);
    harness.intent(Intent::Cancel);
    assert_eq!(order(&harness), before);
    let sent = harness.intent(push);
    asks(&mut harness, &sent, impact.clone());
    layout(&mut harness, |_, channels| channels.swap(0, 1));
    assert!(question(&harness).is_some(), "it stays");
    assert_eq!(
        change(&agree(&mut harness, &impact)).0,
        with(change(&sent).0, &impact)
    );
}

/// Any other refusal is said on the page, as before; also when it answers an
/// agreement.
#[test]
fn another_refusal_is_said() {
    let mut harness = admin_page();
    let sent = out_of_its_category(&mut harness);
    refused(&mut harness, &sent, ErrorCode::ChannelWouldOpen);
    assert!(question(&harness).is_none());
    let error = panel(&harness).error.expect("said");
    assert!(error.starts_with("Déplacement du canal : "), "{error}");

    let sent = category_deleted(&mut harness);
    let impact = opening(1, &[(DISCUSSION, &[], &[MEMBER])]);
    asks(&mut harness, &sent, impact.clone());
    let agreed = agree(&mut harness, &impact);
    // Another admin deleted it first (F569).
    refused(&mut harness, &agreed, ErrorCode::NotFound);
    assert!(question(&harness).is_none() && panel(&harness).error.is_none());
}

/// The page closed, or open on another server, when the server asks: nothing
/// shows over what is there, and the banner says that nothing changed.
#[test]
fn without_its_page_nothing_is_asked() {
    let impact = || opening(1, &[(DISCUSSION, &[], &[MEMBER])]);
    let mut harness = admin_page();
    let sent = out_of_its_category(&mut harness);
    harness.intent(Intent::Admin(AdminIntent::Close));
    asks(&mut harness, &sent, impact());
    assert!(harness.view().modal.is_none());
    let said = harness.view().notice.expect("said").text;
    assert!(said.contains("doit d'abord être confirmé"), "{said}");

    let mut harness = admin_page();
    harness.connect(2, "Beta", Role::Admin);
    let sent = out_of_its_category(&mut harness);
    let Some(crate::app::panels::Panel::Admin(open)) = harness.model.panel.as_mut() else {
        panic!("the page");
    };
    open.server = ServerId(2);
    asks(&mut harness, &sent, impact());
    assert!(question(&harness).is_none());
    assert!(harness.view().notice.is_some());
}

/// The window closes what was open on the page: the card of a member, and the
/// dropdown that asked.
#[test]
fn the_window_takes_the_place_of_what_was_open() {
    let mut harness = admin_page();
    let sent = out_of_its_category(&mut harness);
    harness.intent(open_card(BOB));
    let list = panel(&harness).channels.new_parent;
    harness.intent(Intent::Cancel);
    harness.intent(list.opening().expect("a choice"));
    let impact = opening(1, &[(SALON, &[], &[MEMBER])]);
    asks(&mut harness, &sent, impact);
    assert!(panel(&harness).card.is_none());
    assert!(panel(&harness).channels.new_parent.open.is_none());
}

/// F614, X211: whoever only manages the channels is asked about a shorter
/// duration too; nothing names a role that they were not told.
#[test]
fn whoever_manages_the_channels_sees_no_unknown_role() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.message(A, rights::told(giving(&[ServerRight::ManageChannels], &[])));
    harness.intent(Intent::Admin(AdminIntent::Open));
    let sent = out_of_its_category(&mut harness);
    let leaving = CleanupCount {
        messages: 4,
        ..CleanupCount::default()
    };
    let change = (SALON, (Forever, Forever), (Forever, Days30));
    asks(&mut harness, &sent, shortening(1, &[change], leaving));
    let shown = question(&harness).expect("a window");
    assert_eq!(shown.title, "« salon » sera gardé moins longtemps");
    let part = &shown.channels[0];
    assert_eq!(part.rows[0].before, "Aujourd'hui : messages toujours");
    assert_eq!(part.rows[0].after, "Ensuite : messages 30 jours");
    assert_eq!(
        part.leaving.as_deref(),
        Some("Supprimé tout de suite, environ : 4 messages.")
    );
    harness.intent(Intent::Cancel);

    // A role not in the list here has no name, nor does its number show.
    let sent = out_of_its_category(&mut harness);
    asks(&mut harness, &sent, opening(2, &[(SALON, &[], &[77])]));
    let shown = question(&harness).expect("a window");
    assert_eq!(shown.channels[0].rows[0].after, "Ensuite : un autre rôle");
    // Nor does a channel deleted meanwhile.
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.id != channel(SALON));
    });
    let shown = question(&harness).expect("a window");
    assert_eq!(shown.title, "« un canal » sera visible par plus de monde");
}

/// F579: cut and synchronized again, the window stays and its "yes" is judged
/// by the server as it is then.
#[test]
fn the_window_outlives_a_cut() {
    let mut harness = admin_page();
    let sent = category_deleted(&mut harness);
    let impact = opening(1, &[(DISCUSSION, &[], &[MEMBER])]);
    asks(&mut harness, &sent, impact.clone());
    harness.event(A, ServerEventKind::Synchronized);
    assert_eq!(agree(&mut harness, &impact).len(), 1);
}
