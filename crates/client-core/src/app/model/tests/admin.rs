//! Administration menu: visible to admins only (F40, table of
//! roles), categories and channels (F13), bitrate (F26), server name and password, readable refusals.

use disvoice_protocol::{
    CategoryId, ChannelAudience, ChannelType, ClientMessage, ErrorCode, HistoryMode, Position,
    Role, ServerMessage,
};

use super::{DISCUSSION, Harness, ME, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminServerIntent, AdminTab, AdminTarget, Field, Intent, Step,
};
use crate::app::view::{AdminView, ChannelKindView, ModalView, ServerMenuItem};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

const A: ServerId = ServerId(1);

pub(super) fn admin_harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness
}

pub(super) fn admin(harness: &mut Harness, action: AdminIntent) -> Option<ClientMessage> {
    let commands = harness.intent(Intent::Admin(action));
    request(&commands)
}

pub(super) fn request(commands: &[Command]) -> Option<ClientMessage> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message,
            purpose: Purpose::Admin(_),
            ..
        } => Some(message.clone()),
        _ => None,
    })
}

pub(super) fn panel(harness: &Harness) -> AdminView {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => *view,
        other => panic!("administration menu expected, got {other:?}"),
    }
}

fn category(id: u64) -> CategoryId {
    CategoryId::new(id).unwrap()
}

/// F40 and role table: the menu only exists for an admin; the
/// admin token is offered to members.
#[test]
fn admin_menu_only_for_admins() {
    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    assert!(!member.server_view().admin);
    member.intent(Intent::ToggleServerMenu);
    assert_eq!(
        member.server_view().menu,
        Some(vec![
            ServerMenuItem::AdminToken,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove,
        ])
    );
    member.intent(Intent::Admin(AdminIntent::Open));
    assert!(member.view().modal.is_none());

    let mut harness = admin_harness();
    assert!(harness.server_view().admin);
    assert_eq!(panel(&harness).title, "Alpha");
    // Demoted during the session: the menu disappears.
    harness.message(
        A,
        ServerMessage::RoleChanged {
            user_id: user(ME),
            role: Role::Member,
        },
    );
    assert!(harness.view().modal.is_none());
    assert!(!harness.server_view().admin);
}

/// F13: create categories and channels.
#[test]
fn create_categories_and_channels() {
    let mut harness = admin_harness();
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::CreateCategory)
        ),
        None
    );
    assert!(panel(&harness).error.is_some());
    harness.intent(Intent::Edit(Field::NewCategory, " Raids ".into()));
    let created = admin(
        &mut harness,
        AdminIntent::Channels(AdminChannelIntent::CreateCategory),
    );
    assert!(
        matches!(created, Some(ClientMessage::CreateCategory { name }) if name.as_str() == "Raids")
    );
    assert_eq!(panel(&harness).channels.new_category.text, "");

    harness.intent(Intent::Edit(Field::NewChannel, "vocal 2".into()));
    harness.intent(Intent::Admin(AdminIntent::Channels(
        AdminChannelIntent::SetNewChannelKind(ChannelKindView::Voice),
    )));
    harness.intent(Intent::Admin(AdminIntent::Channels(
        AdminChannelIntent::SetNewChannelCategory(Some(category(2))),
    )));
    assert!(panel(&harness).channels.parents[2].selected);
    let created = harness.intent(Intent::Submit(Field::NewChannel));
    assert_eq!(
        request(&created),
        Some(ClientMessage::CreateChannel {
            category_id: Some(category(2)),
            name: disvoice_protocol::ChannelName::new("vocal 2").unwrap(),
            channel_type: ChannelType::Voice,
        })
    );
}

/// F57, F73: history and access of a channel; the view follows the state
/// broadcast by the server.
#[test]
fn channel_history_and_audience() {
    let mut harness = admin_harness();
    let shown = |harness: &Harness| {
        let view = panel(harness);
        let row = view
            .channels
            .channels
            .into_iter()
            .find(|row| row.id == channel(DISCUSSION))
            .unwrap();
        (row.history.value, row.audience.value)
    };
    let (history, audience) = shown(&harness);
    assert_eq!(
        (history.as_str(), audience.as_str()),
        ("Depuis l'arrivée", "Pour tous")
    );
    let mut layout = harness.states.servers[&A].channels().to_vec();
    for info in &mut layout {
        info.history = HistoryMode::Full;
        info.audience = ChannelAudience::Admins;
    }
    let categories = harness.states.servers[&A].categories().to_vec();
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels: layout,
        },
    );
    let (history, audience) = shown(&harness);
    assert_eq!(history, "Complet");
    assert_eq!(audience, "Réservé aux admins");
}

/// F13: rename and move.
#[test]
fn rename_and_move() {
    let mut harness = admin_harness();
    let target = AdminTarget::Channel(channel(DISCUSSION));
    harness.intent(Intent::Admin(AdminIntent::Channels(
        AdminChannelIntent::StartRename(target),
    )));
    assert_eq!(panel(&harness).channels.rename.unwrap().text, "discussion");
    harness.intent(Intent::Edit(Field::Rename, "blabla".into()));
    let renamed = harness.intent(Intent::Submit(Field::Rename));
    assert!(
        matches!(request(&renamed), Some(ClientMessage::RenameChannel { name, .. }) if name.as_str() == "blabla")
    );

    // Discussion is the first of "Jeux": it does not move up.
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::Move(target, Step::Down))
        ),
        None
    );
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::Move(target, Step::Up))
        ),
        Some(ClientMessage::MoveChannel {
            channel_id: channel(DISCUSSION),
            category_id: Some(category(1)),
            position: Position(1),
        })
    );
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::MoveToCategory(
                channel(DISCUSSION),
                Some(category(2))
            ))
        ),
        Some(ClientMessage::MoveChannel {
            channel_id: channel(DISCUSSION),
            category_id: Some(category(2)),
            position: Position(0),
        })
    );
    let jeux = AdminTarget::Category(category(1));
    assert!(matches!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::Move(jeux, Step::Up))
        ),
        Some(ClientMessage::MoveCategory {
            position: Position(1),
            ..
        })
    ));
}

/// F13: delete, after confirmation.
#[test]
fn delete_after_confirmation() {
    let mut harness = admin_harness();
    let jeux = AdminTarget::Category(category(1));
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Channels(AdminChannelIntent::Delete(jeux))
        ),
        None
    );
    assert!(panel(&harness).confirm.unwrap().contains("Jeux"));
    harness.intent(Intent::Cancel);
    assert!(panel(&harness).confirm.is_none());
    admin(
        &mut harness,
        AdminIntent::Channels(AdminChannelIntent::Delete(jeux)),
    );
    assert_eq!(
        admin(&mut harness, AdminIntent::Confirm),
        Some(ClientMessage::DeleteCategory {
            category_id: category(1)
        })
    );
}

/// Server name and password.
#[test]
fn server_name_and_password() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert_eq!(panel(&harness).server.name.text, "Alpha");
    harness.intent(Intent::Edit(Field::ServerName, "Bêta".into()));
    assert!(matches!(
        admin(&mut harness, AdminIntent::Server(AdminServerIntent::RenameServer)),
        Some(ClientMessage::SetServerName { name }) if name.as_str() == "Bêta"
    ));
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Server(AdminServerIntent::SetPassword)
        ),
        None
    );
    harness.intent(Intent::Edit(Field::ServerPassword, "sésame".into()));
    assert!(matches!(
        admin(
            &mut harness,
            AdminIntent::Server(AdminServerIntent::SetPassword)
        ),
        Some(ClientMessage::SetServerPassword { password: Some(_) })
    ));
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Server(AdminServerIntent::MakePublic)
        ),
        Some(ClientMessage::SetServerPassword { password: None })
    );
}

/// The server's refusals are displayed readably in the menu.
#[test]
fn refusals_are_readable() {
    let mut harness = admin_harness();
    for (code, text) in [
        (ErrorCode::Forbidden, "Action réservée aux admins"),
        (ErrorCode::NotFound, "Introuvable"),
        (ErrorCode::InvalidState, "Action impossible"),
    ] {
        harness.model.request_failed(
            A,
            Purpose::Admin(AdminAction::DeleteChannel),
            &RequestError::Rejected(code),
        );
        let error = panel(&harness).error.expect("refusal shown");
        assert!(error.starts_with("Suppression du canal : "), "{error}");
        assert!(error.contains(text), "{error}");
    }
    harness.intent(Intent::Cancel);
    harness.model.request_failed(
        A,
        Purpose::Admin(AdminAction::Kick),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    assert!(
        harness
            .view()
            .said()
            .map(str::to_owned)
            .unwrap()
            .starts_with("Expulsion")
    );
}
