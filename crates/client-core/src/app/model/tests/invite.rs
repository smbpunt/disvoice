//! Lien d'invitation (F104 à F107) : copie depuis le menu du serveur,
//! lien cliqué pour un nouveau serveur ou un serveur de la liste, lien
//! invalide. Rien n'est ajouté ni contacté sans validation.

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

/// Aucun effet qui contacte ou enregistre un serveur.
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

/// F104 : tout membre copie le lien du serveur affiché, avec l'empreinte
/// connue et sans pseudo ni mot de passe.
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
            .notice
            .is_some_and(|notice| notice.contains("copié"))
    );
    assert_eq!(harness.server_view().menu, None);
}

/// F105 : un lien cliqué ouvre l'ajout prérempli, hôte et empreinte
/// affichés ; rien n'est contacté avant la validation, qui épingle
/// l'empreinte (F107).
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
    let shown = form.invite.expect("lien affiché");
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

/// F105 : sans validation, rien n'est ajouté.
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

/// F105 : un lien invalide est refusé avec un message clair, sans ouvrir
/// le formulaire.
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
        let notice = harness.view().notice.unwrap_or_default();
        assert!(notice.starts_with("Lien d'invitation invalide"), "{notice}");
    }
}

/// F107 : le lien d'un serveur de la liste avec la même empreinte
/// l'affiche, sans rien ajouter.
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

/// F107 : le lien d'un serveur de la liste avec une autre empreinte ouvre
/// l'alerte ; l'empreinte connue est gardée, rien n'est relancé.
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

    // Ni un clic extérieur, ni la confiance (réservée au certificat
    // présenté par le serveur) : seule la fermeture explicite passe.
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

/// Un lien qui arrive pendant un ajout en cours ne l'écrase pas.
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
            .notice
            .is_some_and(|notice| notice.contains("ignoré"))
    );
}

/// Un lien cliqué n'écrase pas un ajout en cours de saisie (pseudo ou
/// mot de passe perdus) ; un formulaire vierge est remplacé.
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
            .notice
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

/// F106, F107 : un lien collé vers un serveur de la liste avec la même
/// empreinte l'ouvre à la validation, sans rien ajouter ni contacter.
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
    // Sans pseudo : ouvrir un serveur connu ne demande rien d'autre.
    nothing_contacted(&harness.intent(Intent::ConfirmAddServer));
    assert!(harness.view().modal.is_none());
    assert_eq!(harness.model.selected(), Some(ServerId(1)));
}

/// F106, F107 : un lien collé vers un serveur de la liste avec une autre
/// empreinte ouvre l'alerte ; l'empreinte connue est gardée.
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
