//! Attenuation of the priority speaker in the "Server" tab of the admin
//! menu (F437, F438, F485): a dropdown, display that follows the answer of
//! the server only, refusal displayed, admins only.

use disvoice_protocol::{
    ClientMessage, ErrorCode, PriorityAttenuation, PriorityEvent, PriorityRequest, Role,
    ServerMessage,
};

use super::{Harness, ME, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminServerIntent, AdminTab, Intent};
use crate::app::view::{ModalView, SelectView};
use crate::i18n::{AdminAction, LanguageChoice};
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

fn line(harness: &Harness) -> Option<SelectView> {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => Some(view.server.attenuation),
        Some(_) | None => None,
    }
}

fn shown(harness: &Harness) -> String {
    line(harness).expect("line shown").value
}

fn set(harness: &mut Harness, value: u32) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::Server(
        AdminServerIntent::SetAttenuation(percent(value)),
    )))
}

/// Opens the dropdown and clicks on this value.
fn click(harness: &mut Harness, value: u32) -> Vec<Command> {
    let view = line(harness).expect("line shown");
    harness.choose(&view, &format!("{value} %"))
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

/// F438, F485: the eleven values, the current one ticked; choosing another
/// asks for it, choosing the current one sends nothing.
#[test]
fn each_choice_asks_for_its_value() {
    let mut harness = server_tab(Role::Admin);
    for current in (0..=100).step_by(10) {
        announced(&mut harness, current);
        let view = line(&harness).expect("line shown");
        assert_eq!(view.title, "Atténuation de la parole prioritaire");
        assert_eq!(view.options.len(), 11);
        for value in (0..=100).step_by(10) {
            let expected = if value == current {
                vec![]
            } else {
                vec![value]
            };
            assert_eq!(asked(&click(&mut harness, value)), expected, "{current}");
        }
    }
}

/// F485: title and values in English.
#[test]
fn the_dropdown_in_english() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    harness.intent(Intent::Admin(AdminIntent::Open));
    let view = line(&harness).expect("line shown");
    assert_eq!(view.title, "Priority speaker attenuation");
    assert_eq!(view.value, "70%");
}

/// F438: the value shown is the one of the server. A choice does not move
/// it, `priority_attenuation_changed` does, even without a choice (another
/// admin, the configuration file).
#[test]
fn the_display_follows_the_server_not_the_choice() {
    let mut harness = server_tab(Role::Admin);
    assert_eq!(shown(&harness), "70 %");
    assert_eq!(asked(&click(&mut harness, 80)), [80]);
    assert_eq!(shown(&harness), "70 %");
    announced(&mut harness, 80);
    assert_eq!(shown(&harness), "80 %");
    announced(&mut harness, 20);
    assert_eq!(shown(&harness), "20 %");
}

/// F438: a refusal is said in the menu, the value does not move, and the
/// next click clears it.
#[test]
fn a_refusal_is_displayed() {
    let mut harness = server_tab(Role::Admin);
    set(&mut harness, 80);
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
    assert_eq!(shown(&harness), "70 %");
    set(&mut harness, 80);
    assert_eq!(error(&harness), None);
}

/// F438: like the rest of the tab, the line is for admins only; it goes
/// with the role, and a member sends nothing.
#[test]
fn only_an_admin_has_the_line() {
    let mut member = server_tab(Role::Member);
    assert_eq!(line(&member), None);
    assert!(set(&mut member, 80).is_empty());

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
    assert!(set(&mut admin, 80).is_empty());
}
