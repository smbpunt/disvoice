//! Link previews in the file (F398, F399, F400): `[link_previews]`,
//! enabled with empty lists when absent, each domain kept in the form the
//! server compares; read, rendered with the comment that says which sites
//! the server contacts, compared, planned without deletion, described and
//! patched.

use disvoice_protocol::{FeatureState, PreviewDomain, PreviewDomains};
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::parse::parse;
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};
use crate::link_preview::domains::DomainLists;

fn with_previews(lines: &str) -> String {
    format!("{FIXTURE}\n[link_previews]\n{lines}\n")
}

fn domains(names: &[&str]) -> PreviewDomains {
    let parsed = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
    PreviewDomains::new(parsed.collect()).unwrap()
}

fn lists(allowed: &[&str], blocked: &[&str]) -> DomainLists {
    DomainLists {
        allowed: domains(allowed),
        blocked: domains(blocked),
    }
}

#[test]
fn the_previews_are_read_and_rendered_with_their_warning() {
    let absent = doc(FIXTURE);
    assert_eq!(absent.settings().link_previews, FeatureState::Enabled);
    assert_eq!(absent.preview_domains(), &DomainLists::default());
    let empty = doc(&with_previews(""));
    assert_eq!(empty.settings().link_previews, FeatureState::Enabled);
    let read = doc(&with_previews(
        "enabled = false\nallowed_domains = [\"Example.COM\", \"bücher.example\"]\n\
         blocked_domains = [\"evil.example.\"]",
    ));
    assert_eq!(read.settings().link_previews, FeatureState::Disabled);
    let expected = lists(&["example.com", "xn--bcher-kva.example"], &["evil.example"]);
    assert_eq!(read.preview_domains(), &expected);
    let rendered = render(&read);
    for line in [
        "[link_previews]",
        "enabled = false",
        "allowed_domains = [\"example.com\", \"xn--bcher-kva.example\"]",
        "blocked_domains = [\"evil.example\"]",
        "# Quand les aperçus sont activés, le serveur contacte les sites cités dans les",
        "# messages, messages privés compris. Ces sites voient l'adresse du serveur,",
        "# jamais celle des membres. Le serveur, ou le programme de musique qui lui est",
        "# relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée ou",
        "# lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux.",
    ] {
        assert!(rendered.contains(line), "{line}: {rendered}");
    }
    assert_eq!(doc(&rendered), read);
    assert_fully_commented(&rendered);
    let default = render(&absent);
    assert!(default.contains("allowed_domains = []"), "{default}");
}

/// F398: an entry that is not a domain, a domain twice, more than 100,
/// or an unknown field are refused, located.
#[test]
fn an_invalid_entry_is_refused() {
    let too_many: Vec<String> = (0..101).map(|n| format!("\"d{n}.example\"")).collect();
    let too_many = format!("blocked_domains = [{}]", too_many.join(", "));
    for refused in [
        "enabled = \"false\"",
        "allowed_domains = \"example.com\"",
        "allowed_domains = [\"https://example.com\"]",
        "allowed_domains = [\"example.com/path\"]",
        "allowed_domains = [\"example.com:443\"]",
        "allowed_domains = [\"localhost\"]",
        "allowed_domains = [\"10.0.0.1\"]",
        "allowed_domains = [\"*.example.com\"]",
        "allowed_domains = [3]",
        "blocked_domains = [\"a.example\", \"A.example\"]",
        too_many.as_str(),
        "domains = []",
    ] {
        let error = parse(&with_previews(refused)).unwrap_err();
        assert!(error.location.line > 1, "{refused}: {error:?}");
    }
    let hundred: Vec<String> = (0..100).map(|n| format!("\"d{n}.example\"")).collect();
    let hundred = format!("blocked_domains = [{}]", hundred.join(", "));
    assert_eq!(
        doc(&with_previews(&hundred))
            .preview_domains()
            .blocked
            .as_slice()
            .len(),
        100
    );
}

/// Disabling and new lists are `modify` of the plan, never deletions;
/// the file is patched both ways, its comments kept.
#[test]
fn a_previews_change_is_planned_without_deletion_and_patched() {
    let before = doc(FIXTURE);
    let after = doc(&with_previews(
        "enabled = false\nallowed_domains = [\"a.example\"]\nblocked_domains = [\"b.example\"]",
    ));
    let changes = diff(&before, &after);
    let expected = [
        Change::SetLinkPreviews {
            from: FeatureState::Enabled,
            to: FeatureState::Disabled,
        },
        Change::SetLinkPreviewDomains {
            from: DomainLists::default(),
            to: lists(&["a.example"], &["b.example"]),
        },
    ];
    assert_eq!(changes.len(), 2);
    for change in &expected {
        assert!(changes.contains(change), "{changes:?}");
        assert!(!change.is_deletion());
    }
    let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    let lines = plan.lines();
    assert!(lines.contains(&"désactive les aperçus de liens (rien n'est effacé)".to_owned()));
    assert!(lines.contains(&"aperçus de liens : autorise a.example, bloque b.example".to_owned()));
    let mut toml: DocumentMut = FIXTURE.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let patched = toml.to_string();
    assert_eq!(doc(&patched), after, "{patched}");
    assert!(patched.contains("# Mes notes sur ce serveur."), "{patched}");
    assert!(
        patched.contains("Ces sites voient l'adresse du serveur"),
        "{patched}"
    );
    let back = diff(&after, &before);
    let mut toml: DocumentMut = patched.parse().unwrap();
    patch(&mut toml, &back).unwrap();
    let restored = toml.to_string();
    assert_eq!(doc(&restored), before);
    assert!(restored.contains("enabled = true"), "{restored}");
    assert!(restored.contains("blocked_domains = []"), "{restored}");
}
