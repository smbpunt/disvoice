//! Menu d'administration : visible des seuls admins (F40, tableau des
//! rôles), catégories et canaux (F13), débit (F26), expulsion et
//! bannissement (F41), nom et mot de passe du serveur, refus lisibles.

use disvoice_protocol::{
    BanDuration, BanSeconds, CategoryId, ChannelAudience, ChannelType, ClientMessage, ErrorCode,
    HistoryMode, Position, Role, ServerMessage,
};

use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, AdminTarget, BanChoice, Field, Intent, Step};
use crate::app::view::{AdminView, ChannelKindView, ModalView, ServerMenuItem};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

const A: ServerId = ServerId(1);

fn admin_harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness
}

fn admin(harness: &mut Harness, action: AdminIntent) -> Option<ClientMessage> {
    let commands = harness.intent(Intent::Admin(action));
    request(&commands)
}

fn request(commands: &[Command]) -> Option<ClientMessage> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message,
            purpose: Purpose::Admin(_),
            ..
        } => Some(message.clone()),
        _ => None,
    })
}

fn panel(harness: &Harness) -> AdminView {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => *view,
        other => panic!("menu d'administration attendu, reçu {other:?}"),
    }
}

fn category(id: u64) -> CategoryId {
    CategoryId::new(id).unwrap()
}

/// F40 et tableau des rôles : le menu n'existe que pour un admin ; le
/// jeton admin est proposé aux membres.
#[test]
fn admin_menu_only_for_admins() {
    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    assert!(!member.server_view().admin);
    member.intent(Intent::ToggleServerMenu);
    assert_eq!(
        member.server_view().menu,
        Some(vec![ServerMenuItem::AdminToken, ServerMenuItem::Remove])
    );
    member.intent(Intent::Admin(AdminIntent::Open));
    assert!(member.view().modal.is_none());

    let mut harness = admin_harness();
    assert!(harness.server_view().admin);
    assert_eq!(panel(&harness).title, "Alpha");
    // Rétrogradé en cours de session : le menu disparaît.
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

/// F13 : créer catégories et canaux.
#[test]
fn create_categories_and_channels() {
    let mut harness = admin_harness();
    assert_eq!(admin(&mut harness, AdminIntent::CreateCategory), None);
    assert!(panel(&harness).error.is_some());
    harness.intent(Intent::Edit(Field::NewCategory, " Raids ".into()));
    let created = admin(&mut harness, AdminIntent::CreateCategory);
    assert!(
        matches!(created, Some(ClientMessage::CreateCategory { name }) if name.as_str() == "Raids")
    );
    assert_eq!(panel(&harness).new_category.text, "");

    harness.intent(Intent::Edit(Field::NewChannel, "vocal 2".into()));
    harness.intent(Intent::Admin(AdminIntent::SetNewChannelKind(
        ChannelKindView::Voice,
    )));
    harness.intent(Intent::Admin(AdminIntent::SetNewChannelCategory(Some(
        category(2),
    ))));
    assert!(panel(&harness).parents[2].selected);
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

/// F57, F73 : historique et accès d'un canal, réglés d'un clic ; la vue
/// suit l'état diffusé par le serveur.
#[test]
fn channel_history_and_audience() {
    let mut harness = admin_harness();
    let shown = |harness: &Harness| {
        let view = panel(harness);
        let row = view
            .channels
            .into_iter()
            .find(|row| row.id == channel(DISCUSSION))
            .unwrap();
        (row.history, row.audience)
    };
    let (history, audience) = shown(&harness);
    assert_eq!(
        (history.label.as_str(), history.highlighted),
        ("Historique depuis l'arrivée", false)
    );
    assert_eq!(
        (audience.label.as_str(), audience.highlighted),
        ("Pour tous", false)
    );
    assert_eq!(
        admin(&mut harness, history.action),
        Some(ClientMessage::SetChannelHistory {
            channel_id: channel(DISCUSSION),
            history: HistoryMode::Full,
        })
    );
    assert_eq!(
        admin(&mut harness, audience.action),
        Some(ClientMessage::SetChannelAudience {
            channel_id: channel(DISCUSSION),
            audience: ChannelAudience::Admins,
        })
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
    assert_eq!(history.label, "Historique complet");
    assert_eq!(audience.label, "Réservé aux admins");
    assert!(history.highlighted && audience.highlighted);
    assert_eq!(
        history.action,
        AdminIntent::SetChannelHistory(channel(DISCUSSION), HistoryMode::SinceJoin)
    );
}

/// F13 : renommer et déplacer.
#[test]
fn rename_and_move() {
    let mut harness = admin_harness();
    let target = AdminTarget::Channel(channel(DISCUSSION));
    harness.intent(Intent::Admin(AdminIntent::StartRename(target)));
    assert_eq!(panel(&harness).rename.unwrap().text, "discussion");
    harness.intent(Intent::Edit(Field::Rename, "blabla".into()));
    let renamed = harness.intent(Intent::Submit(Field::Rename));
    assert!(
        matches!(request(&renamed), Some(ClientMessage::RenameChannel { name, .. }) if name.as_str() == "blabla")
    );

    // Discussion est la première de « Jeux » : elle ne monte pas.
    assert_eq!(
        admin(&mut harness, AdminIntent::Move(target, Step::Down)),
        None
    );
    assert_eq!(
        admin(&mut harness, AdminIntent::Move(target, Step::Up)),
        Some(ClientMessage::MoveChannel {
            channel_id: channel(DISCUSSION),
            category_id: Some(category(1)),
            position: Position(1),
        })
    );
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::MoveToNextCategory(channel(DISCUSSION))
        ),
        Some(ClientMessage::MoveChannel {
            channel_id: channel(DISCUSSION),
            category_id: Some(category(2)),
            position: Position(0),
        })
    );
    let jeux = AdminTarget::Category(category(1));
    assert!(matches!(
        admin(&mut harness, AdminIntent::Move(jeux, Step::Up)),
        Some(ClientMessage::MoveCategory {
            position: Position(1),
            ..
        })
    ));
}

/// F13 : supprimer, après confirmation.
#[test]
fn delete_after_confirmation() {
    let mut harness = admin_harness();
    let jeux = AdminTarget::Category(category(1));
    assert_eq!(admin(&mut harness, AdminIntent::Delete(jeux)), None);
    assert!(panel(&harness).confirm.unwrap().contains("Jeux"));
    harness.intent(Intent::Cancel);
    assert!(panel(&harness).confirm.is_none());
    admin(&mut harness, AdminIntent::Delete(jeux));
    assert_eq!(
        admin(&mut harness, AdminIntent::Confirm),
        Some(ClientMessage::DeleteCategory {
            category_id: category(1)
        })
    );
}

/// F26 : débit d'un canal vocal par pas, borné à 32–128 kbit/s.
#[test]
fn channel_bitrate() {
    let mut harness = admin_harness();
    let salon = panel(&harness)
        .channels
        .into_iter()
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    assert_eq!(salon.bitrate.as_deref(), Some("64 kbit/s"));
    assert!(salon.can_faster && salon.can_slower);
    let faster = admin(
        &mut harness,
        AdminIntent::StepBitrate(channel(SALON), Step::Up),
    );
    assert!(
        matches!(faster, Some(ClientMessage::SetChannelBitrate { bitrate, .. }) if bitrate.kbps() == 80)
    );
    // Un canal texte n'a pas de débit.
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::StepBitrate(channel(DISCUSSION), Step::Up)
        ),
        None
    );
}

/// F41 : expulser après confirmation ; promouvoir.
#[test]
fn kick_and_roles() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let members = panel(&harness).members;
    assert!(
        members
            .iter()
            .any(|member| member.me && member.id == user(ME))
    );
    assert_eq!(admin(&mut harness, AdminIntent::Kick(user(BOB))), None);
    assert_eq!(
        admin(&mut harness, AdminIntent::Confirm),
        Some(ClientMessage::Kick { user_id: user(BOB) })
    );

    assert_eq!(
        admin(&mut harness, AdminIntent::SetRole(user(BOB), Role::Admin)),
        Some(ClientMessage::SetRole {
            user_id: user(BOB),
            role: Role::Admin
        })
    );
}

/// F41 : bannir définitivement ou pour une durée choisie ou saisie.
#[test]
fn timed_and_permanent_bans() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::StartBan(user(BOB))));
    harness.intent(Intent::Admin(AdminIntent::SelectBan(BanChoice::Week)));
    assert_eq!(
        admin(&mut harness, AdminIntent::ConfirmBan),
        Some(ClientMessage::Ban {
            user_id: user(BOB),
            duration: BanDuration::Temporary {
                seconds: BanSeconds::new(7 * 86_400).unwrap()
            },
        })
    );
    harness.intent(Intent::Admin(AdminIntent::StartBan(user(BOB))));
    harness.intent(Intent::Admin(AdminIntent::SelectBan(BanChoice::Custom)));
    harness.intent(Intent::Edit(Field::BanDuration, "deux".into()));
    assert_eq!(admin(&mut harness, AdminIntent::ConfirmBan), None);
    assert!(panel(&harness).ban.unwrap().error.is_some());
    harness.intent(Intent::Edit(Field::BanDuration, "2h".into()));
    let banned = harness.intent(Intent::Submit(Field::BanDuration));
    assert!(matches!(
        request(&banned),
        Some(ClientMessage::Ban { duration: BanDuration::Temporary { seconds }, .. }) if seconds.get() == 7_200
    ));
    harness.intent(Intent::Admin(AdminIntent::StartBan(user(BOB))));
    harness.intent(Intent::Admin(AdminIntent::SelectBan(BanChoice::Permanent)));
    assert!(matches!(
        admin(&mut harness, AdminIntent::ConfirmBan),
        Some(ClientMessage::Ban {
            duration: BanDuration::Permanent,
            ..
        })
    ));
}

/// Nom et mot de passe du serveur.
#[test]
fn server_name_and_password() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert_eq!(panel(&harness).server_name.text, "Alpha");
    harness.intent(Intent::Edit(Field::ServerName, "Bêta".into()));
    assert!(matches!(
        admin(&mut harness, AdminIntent::RenameServer),
        Some(ClientMessage::SetServerName { name }) if name.as_str() == "Bêta"
    ));
    assert_eq!(admin(&mut harness, AdminIntent::SetPassword), None);
    harness.intent(Intent::Edit(Field::ServerPassword, "sésame".into()));
    assert!(matches!(
        admin(&mut harness, AdminIntent::SetPassword),
        Some(ClientMessage::SetServerPassword { password: Some(_) })
    ));
    assert_eq!(
        admin(&mut harness, AdminIntent::MakePublic),
        Some(ClientMessage::SetServerPassword { password: None })
    );
}

/// Les refus du serveur s'affichent lisiblement dans le menu.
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
        let error = panel(&harness).error.expect("refus affiché");
        assert!(error.starts_with("Suppression du canal : "), "{error}");
        assert!(error.contains(text), "{error}");
    }
    harness.intent(Intent::Cancel);
    harness.model.request_failed(
        A,
        Purpose::Admin(AdminAction::Kick),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    assert!(harness.view().notice.unwrap().starts_with("Expulsion"));
}
