//! The lines of the "Server", "Link previews" and "Theme" tabs of the
//! administration.

use disvoice_protocol::{
    ClientMessage, Edit, FeatureState, LinkPreviewEvent, LinkPreviewRequest, LinkPreviewSettings,
    PreviewDomain, PreviewDomains, ServerAccess, ServerMessage, ThemeRequest,
};

use super::super::Harness;
use super::super::member_card::SERVER;
use super::super::server_theme::{announce, give, on_un};
use super::super::storage::panel;
use super::table::{Line, asked, demoted};
use crate::app::intent::{AdminIntent, AdminTab, DomainList, Intent};
use crate::app::themes::samples::{given, theme_id};
use crate::app::view::ConfirmView;

fn tab(mut harness: Harness, tab: AdminTab) -> Harness {
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    harness
}

fn access(harness: &mut Harness, access: ServerAccess) {
    harness.message(SERVER, ServerMessage::ServerAccessChanged { access });
}

fn with_password() -> Harness {
    let mut harness = on_un();
    access(&mut harness, ServerAccess::PasswordProtected);
    tab(harness, AdminTab::Server)
}

fn domains(names: &[&str]) -> PreviewDomains {
    let items = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
    PreviewDomains::new(items.collect()).unwrap()
}

fn told(harness: &mut Harness, allowed: &[&str], blocked: &[&str]) {
    let settings = LinkPreviewSettings {
        state: FeatureState::Enabled,
        allowed_domains: domains(allowed),
        blocked_domains: domains(blocked),
    };
    let event = LinkPreviewEvent::LinkPreviewSettings(settings);
    harness.message(SERVER, ServerMessage::LinkPreview(event));
}

fn with_domains() -> Harness {
    let mut harness = tab(on_un(), AdminTab::LinkPreviews);
    told(
        &mut harness,
        &["a.example", "b.example"],
        &["c.example", "d.example"],
    );
    harness
}

fn domain(harness: &Harness, list: DomainList, name: &str) -> Option<ConfirmView> {
    let settings = panel(harness).link_previews?.settings?;
    let shown = settings
        .lists
        .into_iter()
        .find(|shown| shown.list == list)?;
    let row = shown.domains.into_iter().find(|row| row.name == name)?;
    Some(row.remove)
}

/// The settings sent, as their two lists.
fn lists(message: Option<&ClientMessage>) -> Option<(PreviewDomains, PreviewDomains)> {
    match message {
        Some(ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(sent))) => {
            match (&sent.allowed_domains, &sent.blocked_domains) {
                (Edit::To(allowed), Edit::To(blocked)) => Some((allowed.clone(), blocked.clone())),
                _ => None,
            }
        }
        _ => None,
    }
}

fn with_theme() -> Harness {
    let mut harness = on_un();
    give(&mut harness, SERVER, &given(1, None));
    tab(harness, AdminTab::Theme)
}

pub(super) fn lines() -> [Line; 4] {
    [
        Line {
            name: "password of the server",
            ready: with_password,
            shown: |harness| panel(harness).server.make_public,
            question: "Rendre public ?",
            goes: |command| {
                asked(command) == Some(&ClientMessage::SetServerPassword { password: None })
            },
            // Another admin made it public first.
            gone: |harness| access(harness, ServerAccess::Public),
            in_menu: false,
        },
        Line {
            name: "allowed domain",
            ready: with_domains,
            shown: |harness| domain(harness, DomainList::Allowed, "b.example"),
            question: "Supprimer ?",
            goes: |command| {
                lists(asked(command))
                    == Some((
                        domains(&["a.example"]),
                        domains(&["c.example", "d.example"]),
                    ))
            },
            gone: |harness| told(harness, &["a.example"], &["c.example", "d.example"]),
            in_menu: false,
        },
        Line {
            name: "blocked domain",
            ready: with_domains,
            shown: |harness| domain(harness, DomainList::Blocked, "c.example"),
            question: "Supprimer ?",
            goes: |command| {
                lists(asked(command))
                    == Some((
                        domains(&["a.example", "b.example"]),
                        domains(&["d.example"]),
                    ))
            },
            gone: demoted,
            in_menu: false,
        },
        Line {
            name: "theme of the server",
            ready: with_theme,
            shown: |harness| panel(harness).theme?.remove,
            question: "Supprimer ?",
            goes: |command| {
                asked(command) == Some(&ClientMessage::Theme(ThemeRequest::RemoveServerTheme))
            },
            // Another admin gave another one.
            gone: |harness| {
                announce(harness, SERVER, Some(theme_id(2)));
            },
            in_menu: false,
        },
    ]
}

/// F569: another tab of the administration keeps nothing armed.
#[test]
fn a_tab_of_the_administration_left_keeps_nothing_armed() {
    for line in lines() {
        let mut harness = (line.ready)();
        let target = (line.shown)(&harness).expect("offered").target;
        super::press(&mut harness, &target);
        assert!(harness.view().confirming, "{}", line.name);
        harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
        assert_eq!(harness.model.arming_ends_in(), None, "{}", line.name);
    }
}

/// F579: while the server is away, one press arms nothing.
#[test]
fn nothing_is_asked_while_the_server_is_away() {
    for line in lines() {
        let mut harness = (line.ready)();
        let target = (line.shown)(&harness).expect("offered").target;
        super::super::server_theme::lose(&mut harness, SERVER);
        assert!(
            super::press(&mut harness, &target).is_empty(),
            "{}",
            line.name
        );
        assert!(!harness.view().confirming, "{}", line.name);
    }
}

/// A member has none of these.
#[test]
fn a_member_cannot_arm_them() {
    for line in lines() {
        let mut harness = (line.ready)();
        let target = (line.shown)(&harness).expect("offered").target;
        demoted(&mut harness);
        assert!(
            super::press(&mut harness, &target).is_empty(),
            "{}",
            line.name
        );
        assert!(!harness.view().confirming, "{}", line.name);
    }
}
