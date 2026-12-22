//! Attenuation of the priority speaker in the "Server" tab of the admin
//! menu (F437, F438): − and + from the value of the server, display that
//! follows its answer only, refusal displayed, admins only.

use disvoice_protocol::{
    ClientMessage, ErrorCode, PriorityAttenuation, PriorityEvent, PriorityRequest, Role,
    ServerMessage,
};

use super::{Harness, ME, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, Intent, Step};
use crate::app::view::{AttenuationView, ModalView};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

const A: ServerId = ServerId(1);

fn server_tab(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", role);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    harness
}

fn percent(value: u32) -> PriorityAttenuation {
    PriorityAttenuation::from_percent(value).unwrap()
}

/// The server announces its value.
fn announced(harness: &mut Harness, value: u32) {
    let event = PriorityEvent::PriorityAttenuationChanged {
        percent: percent(value),
    };
    harness.message(A, ServerMessage::Priority(event));
}

fn line(harness: &Harness) -> Option<AttenuationView> {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => Some(view.attenuation),
        Some(_) | None => None,
    }
}

fn shown(harness: &Harness) -> (String, bool, bool) {
    let line = line(harness).expect("line shown");
    (line.value, line.can_lower, line.can_raise)
}

fn click(harness: &mut Harness, step: Step) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::StepAttenuation(step)))
}

/// Attenuations asked by these commands, each to the server of the menu and
/// under its own name.
fn asked(commands: &[Command]) -> Vec<u32> {
    commands
        .iter()
        .map(|command| match command {
            Command::Request {
                server: A,
                message:
                    ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { percent }),
                purpose: Purpose::Admin(AdminAction::PriorityAttenuation),
            } => percent.percent(),
            other => panic!("attenuation request expected, got {other:?}"),
        })
        .collect()
}

/// F438: from each of the eleven values, − and + ask at once for the next
/// one; at 0 and 100 the button is off and nothing is sent.
#[test]
fn each_click_asks_for_the_next_value_within_the_limits() {
    let mut harness = server_tab(Role::Admin);
    for value in (0..=100).step_by(10) {
        announced(&mut harness, value);
        let lower: Vec<u32> = value.checked_sub(10).into_iter().collect();
        let higher: Vec<u32> = Some(value + 10)
            .filter(|next| *next <= 100)
            .into_iter()
            .collect();
        assert_eq!(
            shown(&harness),
            (format!("{value} %"), !lower.is_empty(), !higher.is_empty())
        );
        assert_eq!(asked(&click(&mut harness, Step::Down)), lower, "{value}");
        assert_eq!(asked(&click(&mut harness, Step::Up)), higher, "{value}");
    }
}

/// F438: the value shown is the one of the server. A click does not move
/// it, `priority_attenuation_changed` does, even without a click (another
/// admin, the configuration file); the next click starts from there.
#[test]
fn the_display_follows_the_server_not_the_click() {
    let mut harness = server_tab(Role::Admin);
    assert_eq!(shown(&harness).0, "70 %");
    assert_eq!(asked(&click(&mut harness, Step::Up)), [80]);
    assert_eq!(shown(&harness).0, "70 %");
    announced(&mut harness, 80);
    assert_eq!(shown(&harness).0, "80 %");
    announced(&mut harness, 20);
    assert_eq!(shown(&harness).0, "20 %");
    assert_eq!(asked(&click(&mut harness, Step::Down)), [10]);
}

/// F438: a refusal is said in the menu, the value does not move, and the
/// next click clears it.
#[test]
fn a_refusal_is_displayed() {
    let mut harness = server_tab(Role::Admin);
    click(&mut harness, Step::Up);
    harness.model.request_failed(
        A,
        Purpose::Admin(AdminAction::PriorityAttenuation),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    let error = |harness: &Harness| match harness.view().modal {
        Some(ModalView::Admin(view)) => view.error,
        other => panic!("administration menu expected, got {other:?}"),
    };
    let text = error(&harness).expect("refusal shown");
    assert!(
        text.starts_with("Atténuation de la parole prioritaire : "),
        "{text}"
    );
    assert!(text.contains("Action réservée aux admins"), "{text}");
    assert_eq!(shown(&harness).0, "70 %");
    click(&mut harness, Step::Up);
    assert_eq!(error(&harness), None);
}

/// F438: like the rest of the tab, the line is for admins only; it goes
/// with the role, and a member sends nothing.
#[test]
fn only_an_admin_has_the_line() {
    let mut member = server_tab(Role::Member);
    assert_eq!(line(&member), None);
    assert!(click(&mut member, Step::Up).is_empty());

    let mut admin = server_tab(Role::Admin);
    assert!(line(&admin).is_some());
    admin.message(
        A,
        ServerMessage::RoleChanged {
            user_id: user(ME),
            role: Role::Member,
        },
    );
    assert_eq!(line(&admin), None);
    assert!(click(&mut admin, Step::Up).is_empty());
}
