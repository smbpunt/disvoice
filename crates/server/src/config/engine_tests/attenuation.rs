//! Attenuation of the priority speaker in the file (F437, F438):
//! `priority_attenuation_percent` next to the bitrate of the shares, 70 when
//! absent, read, rendered, compared, described and patched.

use disvoice_protocol::PriorityAttenuation;
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::parse::{Problem, parse};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc, edited};

/// The fixture with `priority_attenuation_percent = <value>`.
fn with_attenuation(value: &str) -> String {
    edited(
        "default_bitrate_kbps = 64\n",
        &format!("default_bitrate_kbps = 64\npriority_attenuation_percent = {value}\n"),
    )
}

fn percent(value: u32) -> PriorityAttenuation {
    PriorityAttenuation::from_percent(value).unwrap()
}

#[test]
fn the_attenuation_is_read_and_rendered_next_to_the_share_bitrate() {
    assert_eq!(doc(FIXTURE).settings().priority_attenuation, percent(70));
    let set = doc(&with_attenuation("40"));
    assert_eq!(set.settings().priority_attenuation, percent(40));
    let rendered = render(&set);
    let share = rendered.find("share_max_bitrate_kbps = ").unwrap();
    let attenuation = rendered.find("priority_attenuation_percent = 40").unwrap();
    let admins = rendered.find("admins = ").unwrap();
    assert!(share < attenuation && attenuation < admins, "{rendered}");
    assert_eq!(doc(&rendered), set);
    assert_fully_commented(&rendered);
}

/// F437: the eleven values and nothing else, the refusal located and
/// explained.
#[test]
fn the_file_refuses_an_attenuation_outside_the_steps() {
    let accepted: Vec<i32> = (-20..=120)
        .filter(|value| parse(&with_attenuation(&value.to_string())).is_ok())
        .collect();
    assert_eq!(accepted, [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    for refused in ["70.0", "\"70\"", "true"] {
        assert!(parse(&with_attenuation(refused)).is_err(), "{refused}");
    }
    let error = parse(&with_attenuation("75")).unwrap_err();
    assert_eq!(
        error.problem,
        Problem::InvalidValue {
            field: "priority_attenuation_percent",
            reason: "de 0 à 100, par pas de 10".to_owned(),
        }
    );
    assert_eq!(error.location.line, 9);
}

/// A change is a `modify` of the plan, never a deletion; the file is
/// patched both ways, its comments kept.
#[test]
fn an_attenuation_change_is_planned_and_patched() {
    let (before, after) = (doc(FIXTURE), doc(&with_attenuation("0")));
    let changes = diff(&before, &after);
    let expected = Change::SetPriorityAttenuation {
        from: percent(70),
        to: percent(0),
    };
    assert_eq!(changes, std::slice::from_ref(&expected));
    let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    assert_eq!(
        plan.lines(),
        ["passe l'atténuation de la parole prioritaire de 70 à 0 %"]
    );
    let mut toml: DocumentMut = FIXTURE.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let patched = toml.to_string();
    assert_eq!(doc(&patched), after, "{patched}");
    assert!(patched.contains("# Mes notes sur ce serveur."), "{patched}");
    assert_fully_commented(&patched);
    patch(&mut toml, &diff(&after, &before)).unwrap();
    assert_eq!(doc(&toml.to_string()), before);
}
