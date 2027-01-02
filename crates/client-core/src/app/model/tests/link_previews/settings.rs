//! The "Link previews" tab of the admin menu (F398 to F400): asked when
//! shown, it follows `link_preview_settings` (answer and broadcast), sends
//! the switch or the list touched alone (F624), reads a domain before it goes and says the
//! refusals, « Domaine invalide. » included.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, Edit, ErrorCode, FeatureState, LinkPreviewEvent, LinkPreviewRequest,
    LinkPreviewSettings, LinkPreviewSettingsEdit, PreviewDomain, PreviewDomains, ServerMessage,
};

use super::super::{Harness, gesture_lines};
use super::SERVER;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, DomainList, Field, Intent, LinkPreviewIntent};
use crate::app::model::preview_settings::PreviewSettingsRequest;
use crate::app::view::{AdminPreviewsView, AdminView, DomainListView, ModalView};
use crate::servers::RequestError;

const F400: &str = "Quand les aperçus sont activés, le serveur contacte les sites cités dans \
                    les messages, messages privés compris. Ces sites voient l'adresse du \
                    serveur, jamais celle des membres. Le serveur, ou le programme de musique \
                    qui lui est relié, contacte aussi YouTube quand une musique ou une vidéo est \
                    cherchée ou lancée, même si les aperçus sont désactivés ou YouTube bloqué pour \
                    eux.";

fn domains(names: &[&str]) -> PreviewDomains {
    let items = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
    PreviewDomains::new(items.collect()).unwrap()
}

fn settings(state: FeatureState, allowed: &[&str], blocked: &[&str]) -> LinkPreviewSettings {
    LinkPreviewSettings {
        state,
        allowed_domains: domains(allowed),
        blocked_domains: domains(blocked),
    }
}

/// The switch alone.
fn switch(state: FeatureState) -> LinkPreviewSettingsEdit {
    LinkPreviewSettingsEdit {
        state: Edit::To(state),
        ..LinkPreviewSettingsEdit::default()
    }
}

/// The allowed list alone.
fn allowed(names: &[&str]) -> LinkPreviewSettingsEdit {
    LinkPreviewSettingsEdit {
        allowed_domains: Edit::To(domains(names)),
        ..LinkPreviewSettingsEdit::default()
    }
}

/// The blocked list alone.
fn blocked(names: &[&str]) -> LinkPreviewSettingsEdit {
    LinkPreviewSettingsEdit {
        blocked_domains: Edit::To(domains(names)),
        ..LinkPreviewSettingsEdit::default()
    }
}

/// The server tells the settings (answer or broadcast).
fn told(harness: &mut Harness, settings: LinkPreviewSettings) {
    let event = LinkPreviewEvent::LinkPreviewSettings(settings);
    harness.message(SERVER, ServerMessage::LinkPreview(event));
}

/// Requests of the tab among the effects.
fn sent(commands: &[Command]) -> Vec<(LinkPreviewRequest, PreviewSettingsRequest)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request {
                message: ClientMessage::LinkPreview(request),
                purpose: Purpose::PreviewSettings(why),
                ..
            } => Some((request.clone(), *why)),
            _ => None,
        })
        .collect()
}

/// What a change sends.
fn written(commands: &[Command]) -> LinkPreviewSettingsEdit {
    match sent(commands).as_slice() {
        [(LinkPreviewRequest::SetLinkPreviewSettings(edit), PreviewSettingsRequest::Write)] => {
            edit.clone()
        }
        other => panic!("one change expected: {other:?}"),
    }
}

fn admin_view(harness: &Harness) -> AdminView {
    match harness.view().modal {
        Some(ModalView::Admin(admin)) => *admin,
        other => panic!("admin menu expected: {other:?}"),
    }
}

fn tab(harness: &Harness) -> AdminPreviewsView {
    admin_view(harness)
        .link_previews
        .expect("link previews tab")
}

fn list(harness: &Harness, which: DomainList) -> DomainListView {
    let settings = tab(harness).settings.expect("settings read");
    let shown = settings.lists.into_iter().find(|shown| shown.list == which);
    shown.expect("list shown")
}

fn names(harness: &Harness, which: DomainList) -> Vec<String> {
    let rows = list(harness, which).domains;
    rows.into_iter().map(|row| row.name).collect()
}

/// An admin whose menu shows the tab; the settings asked.
fn shown() -> (Harness, Vec<Command>) {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let commands = harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::LinkPreviews)));
    (harness, commands)
}

/// The tab with these settings told.
fn read(allowed: &[&str], blocked: &[&str]) -> Harness {
    let (mut harness, _) = shown();
    told(
        &mut harness,
        settings(FeatureState::Enabled, allowed, blocked),
    );
    harness
}

fn answer(harness: &mut Harness, why: PreviewSettingsRequest, result: Result<(), RequestError>) {
    let purpose = Purpose::PreviewSettings(why);
    harness
        .model
        .request_answered(SERVER, purpose, result, &harness.states);
}

fn link(action: LinkPreviewIntent) -> Intent {
    Intent::LinkPreview(action)
}

/// F399, F400: showing the tab asks the settings; until they come, it says
/// so, with the sentence of F400; they come and the tab shows them.
#[test]
fn the_tab_asks_the_settings_and_says_what_the_server_contacts() {
    let (mut harness, commands) = shown();
    assert_eq!(
        sent(&commands),
        [(
            LinkPreviewRequest::GetLinkPreviewSettings,
            PreviewSettingsRequest::Read
        )]
    );
    let view = tab(&harness);
    assert_eq!(view.contacts, F400);
    assert_eq!(view.reading.as_deref(), Some("Lecture des réglages…"));
    assert!(view.settings.is_none());
    told(
        &mut harness,
        settings(FeatureState::Enabled, &["a.example"], &[]),
    );
    let view = tab(&harness);
    assert!(view.reading.is_none());
    let settings = view.settings.unwrap();
    assert_eq!(settings.state, "Aperçus de liens activés");
    assert_eq!(settings.toggle.label, "Désactiver");
    assert_eq!(names(&harness, DomainList::Allowed), ["a.example"]);
    let blocked = list(&harness, DomainList::Blocked);
    assert_eq!(blocked.empty.as_deref(), Some("Aucun domaine."));
    assert_eq!(blocked.count, "0 sur 100");
    // Another tab shows nothing of it.
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert!(admin_view(&harness).link_previews.is_none());
}

/// F399, F624: the switch sends the other state alone, so that the lists stay
/// as the server has them; the tab follows the broadcast, not the click.
#[test]
fn the_switch_goes_alone() {
    let mut harness = read(&["a.example"], &["b.example"]);
    let toggle = tab(&harness).settings.unwrap().toggle;
    let commands = harness.intent(toggle.intent);
    assert_eq!(written(&commands), switch(FeatureState::Disabled));
    assert_eq!(
        tab(&harness).settings.unwrap().state,
        "Aperçus de liens activés"
    );
    told(
        &mut harness,
        settings(FeatureState::Disabled, &["a.example"], &["b.example"]),
    );
    let settings = tab(&harness).settings.unwrap();
    assert_eq!(settings.state, "Aperçus de liens désactivés");
    assert_eq!(settings.toggle.label, "Activer");
}

/// F398: a domain typed goes as the protocol writes it, at the end of its
/// list; the `ack` empties the field; Enter adds too.
#[test]
fn a_domain_typed_is_added_then_its_field_empties() {
    let mut harness = read(&["a.example"], &[]);
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        " Evil.Example. ".into(),
    ));
    let commands = harness.intent(link(LinkPreviewIntent::AddDomain(DomainList::Allowed)));
    let next = written(&commands);
    assert_eq!(next, allowed(&["a.example", "evil.example"]));
    answer(&mut harness, PreviewSettingsRequest::Write, Ok(()));
    let field = list(&harness, DomainList::Allowed).field.unwrap();
    assert_eq!(field.text, "");
    harness.intent(Intent::Edit(
        Field::PreviewBlockedDomain,
        "b.example".into(),
    ));
    let commands = harness.intent(Intent::Submit(Field::PreviewBlockedDomain));
    assert_eq!(written(&commands), blocked(&["b.example"]));
}

/// F398: an entry that is not a domain, or a domain already listed, sends
/// nothing and is said; the server's `malformed_message` says « Domaine
/// invalide. », its other refusals why.
#[test]
fn refusals_are_said_in_the_tab() {
    let mut harness = read(&["a.example"], &[]);
    for typed in [
        "https://x.example/",
        "192.168.0.1",
        "localhost",
        "a b.example",
    ] {
        harness.intent(Intent::Edit(Field::PreviewAllowedDomain, typed.into()));
        let commands = harness.intent(link(LinkPreviewIntent::AddDomain(DomainList::Allowed)));
        assert!(sent(&commands).is_empty(), "{typed}");
        assert_eq!(tab(&harness).error.as_deref(), Some("Domaine invalide."));
    }
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "A.example".into(),
    ));
    let commands = harness.intent(link(LinkPreviewIntent::AddDomain(DomainList::Allowed)));
    assert!(sent(&commands).is_empty());
    assert_eq!(
        tab(&harness).error.as_deref(),
        Some("Ce domaine est déjà dans la liste.")
    );
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "z.example".into(),
    ));
    let commands = harness.intent(link(LinkPreviewIntent::AddDomain(DomainList::Allowed)));
    assert_eq!(tab(&harness).error, None);
    assert_eq!(sent(&commands).len(), 1);
    let refused = Err(RequestError::Rejected(ErrorCode::MalformedMessage));
    answer(&mut harness, PreviewSettingsRequest::Write, refused);
    assert_eq!(tab(&harness).error.as_deref(), Some("Domaine invalide."));
    let field = list(&harness, DomainList::Allowed).field.unwrap();
    assert_eq!(field.text, "z.example", "the entry stays to correct");
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    answer(&mut harness, PreviewSettingsRequest::Write, refused);
    let error = tab(&harness).error.unwrap_or_default();
    assert!(
        error.starts_with("Réglage des aperçus refusé : "),
        "{error}"
    );
    answer(
        &mut harness,
        PreviewSettingsRequest::Read,
        Err(RequestError::NotConnected),
    );
    let error = tab(&harness).error.unwrap_or_default();
    assert!(
        error.starts_with("Réglages des aperçus non lus : "),
        "{error}"
    );
}

/// F398, F624: the trash of a domain sends its list without it, and that list
/// alone.
#[test]
fn a_domain_is_removed_from_its_list() {
    let mut harness = read(&["a.example", "b.example"], &["c.example"]);
    let row = list(&harness, DomainList::Allowed).domains.remove(0);
    assert_eq!(
        (row.name.as_str(), row.remove.hint.as_str()),
        ("a.example", "Retirer le domaine de la liste")
    );
    let commands = gesture_lines::press_twice(&mut harness, &row.remove);
    assert_eq!(written(&commands), allowed(&["b.example"]));
}

/// F398: a list of 100 domains has no field nor « Ajouter », and says why;
/// the cap holds even if asked.
#[test]
fn a_full_list_says_its_cap() {
    let full: Vec<String> = (0..100).map(|n| format!("d{n}.example")).collect();
    let full: Vec<&str> = full.iter().map(String::as_str).collect();
    let mut harness = read(&full, &[]);
    let allowed = list(&harness, DomainList::Allowed);
    assert_eq!(allowed.count, "100 sur 100");
    assert!(allowed.field.is_none() && allowed.add.is_none());
    assert_eq!(
        allowed.full.as_deref(),
        Some("Liste pleine : 100 domaines au plus par liste.")
    );
    assert!(list(&harness, DomainList::Blocked).add.is_some());
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "x.example".into(),
    ));
    let commands = harness.intent(link(LinkPreviewIntent::AddDomain(DomainList::Allowed)));
    assert!(sent(&commands).is_empty());
}

/// F399: a change by another admin or by the file comes by broadcast and
/// is shown at once.
#[test]
fn the_tab_follows_the_broadcast() {
    let mut harness = read(&[], &[]);
    told(
        &mut harness,
        settings(FeatureState::Enabled, &[], &["spam.example"]),
    );
    assert_eq!(names(&harness, DomainList::Blocked), ["spam.example"]);
}

/// The actions of the tab send nothing when it is not shown, nor before
/// the settings are known; a member has no admin menu.
#[test]
fn nothing_goes_outside_the_tab() {
    let (mut harness, _) = shown();
    let commands = harness.intent(link(LinkPreviewIntent::SetEnabled(FeatureState::Disabled)));
    assert!(sent(&commands).is_empty(), "settings not known yet");
    told(&mut harness, settings(FeatureState::Enabled, &[], &[]));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let commands = harness.intent(link(LinkPreviewIntent::SetEnabled(FeatureState::Disabled)));
    assert!(sent(&commands).is_empty());

    let mut member = Harness::new();
    member.connect(1, "Un", Role::Member);
    member.intent(Intent::Admin(AdminIntent::Open));
    let commands = member.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::LinkPreviews)));
    assert!(sent(&commands).is_empty());
    assert!(member.view().modal.is_none());
}

/// Two quick changes both count: the second builds on the first of its list,
/// sent and not yet told back; once both are answered, the told settings count.
#[test]
fn two_quick_changes_both_count() {
    let mut harness = read(&[], &[]);
    harness.intent(Intent::Edit(
        Field::PreviewBlockedDomain,
        "b.example".into(),
    ));
    let add = |list| link(LinkPreviewIntent::AddDomain(list));
    let commands = harness.intent(add(DomainList::Blocked));
    assert_eq!(written(&commands), blocked(&["b.example"]));
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "a.example".into(),
    ));
    let commands = harness.intent(add(DomainList::Allowed));
    assert_eq!(written(&commands), allowed(&["a.example"]));
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "z.example".into(),
    ));
    let commands = harness.intent(add(DomainList::Allowed));
    assert_eq!(written(&commands), allowed(&["a.example", "z.example"]));
    harness.intent(Intent::Edit(
        Field::PreviewAllowedDomain,
        "a.example".into(),
    ));
    answer(&mut harness, PreviewSettingsRequest::Write, Ok(()));
    answer(&mut harness, PreviewSettingsRequest::Write, Ok(()));
    answer(&mut harness, PreviewSettingsRequest::Write, Ok(()));
    for which in [DomainList::Allowed, DomainList::Blocked] {
        let field = list(&harness, which).field.unwrap();
        assert_eq!(field.text, "", "{which:?} emptied by its own ack");
    }
    told(
        &mut harness,
        settings(FeatureState::Enabled, &[], &["c.example"]),
    );
    let commands = harness.intent(link(LinkPreviewIntent::SetEnabled(FeatureState::Disabled)));
    assert_eq!(written(&commands), switch(FeatureState::Disabled));
}
