//! Invitation link (F104 to F107): copy from the server menu,
//! link clicked for a new server or a server of the list, invalid
//! link. Nothing is added or contacted without validation.

use disvoice_protocol::Role;

use super::Harness;
use crate::address::ServerAddress;
use crate::app::command::{Command, Origin};
use crate::app::intent::{Field, Intent};
use crate::app::view::{ModalView, ServerMenuItem};
use crate::fingerprint::Fingerprint;
use crate::invite::Invite;
use crate::servers::ServerId;

pub(super) fn link(host: &str, certificate: &[u8]) -> (Invite, String) {
    let address: ServerAddress = host.parse().unwrap();
    let invite = Invite::new(address, Fingerprint::of_certificate(certificate));
    let text = invite.to_string();
    (invite, text)
}

/// No effect that contacts or saves a server.
fn nothing_contacted(commands: &[Command]) {
    assert!(
        !commands.iter().any(|command| matches!(
            command,
            Command::Connect { .. }
                | Command::Reconnect(_)
                | Command::TrustCertificate { .. }
                | Command::SaveServers(_)
        )),
        "{commands:?}"
    );
}

/// F104: any member copies the displayed server's link, with the known
/// fingerprint and without nickname or password.
#[test]
fn the_server_menu_copies_the_invite_link() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    let address: ServerAddress = "serveur1.example.org".parse().unwrap();
    let pin = Fingerprint::of_certificate(b"serveur 1");
    harness.states.pins.insert(address.clone(), pin);
    harness.intent(Intent::ToggleServerMenu);
    let server = harness.server_view();
    assert_eq!(
        server.menu,
        Some(vec![
            ServerMenuItem::CopyInvite,
            ServerMenuItem::AdminToken,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove
        ])
    );
    let expected = Invite::new(address, pin).to_string();
    assert_eq!(server.invite.as_deref(), Some(expected.as_str()));
    assert!(!expected.contains("alice"));

    let commands = harness.intent(ServerMenuItem::CopyInvite.intent(server.id));
    assert!(commands.is_empty());
    assert!(
        harness
            .view()
            .said()
            .is_some_and(|notice| notice.contains("copié"))
    );
    assert_eq!(harness.server_view().menu, None);
}

/// F105: a clicked link opens the prefilled add, host and fingerprint
/// displayed; nothing is contacted before validation, which pins
/// the fingerprint (F107).
#[test]
fn a_clicked_link_prefills_the_form_and_pins_on_confirmation() {
    let mut harness = Harness::new();
    let (invite, text) = link("jeux.example.org:9000", b"certificat");
    let commands = harness.intent(Intent::OpenInvite(text));
    nothing_contacted(&commands);
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert_eq!(form.host.text, "jeux.example.org");
    assert_eq!(form.port.text, "9000");
    let shown = form.invite.expect("link displayed");
    assert_eq!(shown.server, "jeux.example.org:9000");
    assert_eq!(shown.fingerprint, invite.fingerprint().to_string());

    harness.intent(Intent::Edit(Field::Nickname, "alice".to_owned()));
    let commands = harness.intent(Intent::ConfirmAddServer);
    let [
        Command::Connect {
            request,
            origin: Origin::Form,
            pin,
        },
    ] = commands.as_slice()
    else {
        panic!("connexion attendue : {commands:?}");
    };
    assert_eq!(request.address, *invite.address());
    assert_eq!(*pin, Some(invite.fingerprint()));
}

/// F105: without validation, nothing is added.
#[test]
fn a_cancelled_link_adds_nothing() {
    let mut harness = Harness::new();
    let (_, text) = link("jeux.example.org:9000", b"certificat");
    harness.intent(Intent::OpenInvite(text));
    let commands = harness.intent(Intent::Cancel);
    nothing_contacted(&commands);
    assert!(harness.view().modal.is_none());
    assert!(harness.model.saved.iter().next().is_none());
}

/// F105: an invalid link is refused with a clear message, without opening
/// the form.
#[test]
fn an_invalid_link_is_refused_clearly() {
    let mut harness = Harness::new();
    let (_, text) = link("jeux.example.org:9000", b"certificat");
    for bad in [
        text[..text.len() - 1].to_owned(),
        text.replace("disvoice", "https"),
        format!("{text}{}", "0".repeat(600)),
    ] {
        let commands = harness.intent(Intent::OpenInvite(bad));
        nothing_contacted(&commands);
        assert!(harness.view().modal.is_none());
        let notice = harness.view().said().unwrap_or_default().to_owned();
        assert!(notice.starts_with("Lien d'invitation invalide"), "{notice}");
    }
}

/// F107: the link of a server of the list with the same fingerprint
/// displays it, without adding anything.
#[test]
fn a_link_to_a_listed_server_with_the_same_fingerprint_opens_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
    let (invite, text) = link("serveur1.example.org", b"serveur 1");
    harness
        .states
        .pins
        .insert(invite.address().clone(), invite.fingerprint());
    let commands = harness.intent(Intent::OpenInvite(text));
    nothing_contacted(&commands);
    assert_eq!(harness.model.selected(), Some(ServerId(1)));
    assert!(harness.view().modal.is_none());
}

/// F107: the link of a server of the list with a different fingerprint opens
/// the alert; the known fingerprint is kept, nothing is relaunched.
#[test]
fn a_link_with_another_fingerprint_raises_the_alert_and_keeps_the_known_one() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let known = Fingerprint::of_certificate(b"serveur 1");
    let (invite, text) = link("serveur1.example.org", b"usurpateur");
    harness.states.pins.insert(invite.address().clone(), known);
    let commands = harness.intent(Intent::OpenInvite(text));
    nothing_contacted(&commands);
    let Some(ModalView::InviteMismatch(alert)) = harness.view().modal else {
        panic!("alerte attendue");
    };
    assert_eq!(alert.expected, known.to_string());
    assert_eq!(alert.presented, invite.fingerprint().to_string());

    // Neither an outside click, nor trust (reserved to the certificate
    // presented by the server): only explicit closing goes through.
    nothing_contacted(&harness.intent(Intent::DismissOutside));
    nothing_contacted(&harness.intent(Intent::TrustCertificate));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::InviteMismatch(_))
    ));
    nothing_contacted(&harness.intent(Intent::Cancel));
    assert!(harness.view().modal.is_none());
    assert_eq!(harness.model.selected(), Some(ServerId(1)));
}

/// A link that arrives during an add in progress does not overwrite it.
#[test]
fn a_link_does_not_replace_a_pending_addition() {
    let mut harness = Harness::new();
    let (_, first) = link("a.example.org:1", b"a");
    let (_, second) = link("b.example.org:2", b"b");
    harness.intent(Intent::OpenInvite(first));
    harness.intent(Intent::Edit(Field::Nickname, "alice".to_owned()));
    harness.intent(Intent::ConfirmAddServer);
    let commands = harness.intent(Intent::OpenInvite(second));
    nothing_contacted(&commands);
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert_eq!(form.host.text, "a.example.org");
    assert!(
        harness
            .view()
            .said()
            .is_some_and(|notice| notice.contains("ignoré"))
    );
}

/// A clicked link does not overwrite an add being typed (nickname or
/// password lost); a blank form is replaced.
#[test]
fn a_link_does_not_overwrite_a_typed_form() {
    let mut harness = Harness::new();
    let (_, text) = link("jeux.example.org:9000", b"certificat");
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Nickname, "alice".to_owned()));
    nothing_contacted(&harness.intent(Intent::OpenInvite(text.clone())));
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert_eq!(
        (form.host.text.as_str(), form.nickname.text.as_str()),
        ("", "alice")
    );
    assert!(
        harness
            .view()
            .said()
            .is_some_and(|notice| notice.contains("ignoré"))
    );

    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::OpenInvite(text));
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert_eq!(form.host.text, "jeux.example.org");
}

/// F106, F107: a pasted link to a server of the list with the same
/// fingerprint opens it on validation, without adding or contacting anything.
#[test]
fn a_pasted_link_to_a_listed_server_opens_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    let (invite, text) = link("serveur1.example.org", b"serveur 1");
    harness
        .states
        .pins
        .insert(invite.address().clone(), invite.fingerprint());
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Host, text));
    // Without a nickname: opening a known server asks for nothing else.
    nothing_contacted(&harness.intent(Intent::ConfirmAddServer));
    assert!(harness.view().modal.is_none());
    assert_eq!(harness.model.selected(), Some(ServerId(1)));
}

/// F106, F107: a pasted link to a server of the list with a different
/// fingerprint opens the alert; the known fingerprint is kept.
#[test]
fn a_pasted_link_with_another_fingerprint_raises_the_alert() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let known = Fingerprint::of_certificate(b"serveur 1");
    let (invite, text) = link("serveur1.example.org", b"usurpateur");
    harness.states.pins.insert(invite.address().clone(), known);
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Host, text));
    harness.intent(Intent::Edit(Field::Nickname, "alice".to_owned()));
    nothing_contacted(&harness.intent(Intent::ConfirmAddServer));
    let Some(ModalView::InviteMismatch(alert)) = harness.view().modal else {
        panic!("alerte attendue");
    };
    assert_eq!(alert.expected, known.to_string());
    assert_eq!(alert.presented, invite.fingerprint().to_string());
    assert_eq!(harness.states.pins.get(invite.address()), Some(&known));
}
