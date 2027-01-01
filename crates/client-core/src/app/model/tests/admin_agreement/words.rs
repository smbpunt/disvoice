//! What the window says (F596, F609, F614), in French and in English.

use super::super::admin_page_escape::page;
use super::super::admin_roles::{MEMBER, MODERATOR, chain, told};
use super::super::{ANNONCES, DISCUSSION, SALON};
use super::*;
use crate::app::intent::{AdminChannelIntent, AdminTab, AdminTarget};
use crate::app::view::ChangedChannelView;
use crate::i18n::LanguageChoice;
use Retention::{Days7, Days30, Days365, Forever};

/// The window for this impact, in this language.
fn shown(language: LanguageChoice, impact: Impact) -> AdminQuestionView {
    let mut harness = page(AdminTab::Channels);
    harness.message(A, told(&chain()));
    // Chosen elsewhere: the page takes only its own actions.
    harness.intent(Intent::Admin(AdminIntent::Close));
    harness.intent(Intent::SetLanguage(language));
    harness.intent(Intent::Admin(AdminIntent::Open));
    let target = AdminTarget::Category(disvoice_protocol::CategoryId::new(1).unwrap());
    let delete = AdminIntent::Channels(AdminChannelIntent::Delete(target));
    let sent = harness.intent(Intent::Admin(delete));
    asks(&mut harness, &sent, impact);
    question(&harness).expect("a window")
}

fn row(name: &str, before: &str, after: &str) -> ChangedChannelView {
    ChangedChannelView {
        name: name.into(),
        before: before.into(),
        after: after.into(),
    }
}

/// A change that does both: the channels that open, then those kept for less
/// time, each with what it changes only, then what leaves.
fn both() -> Impact {
    let leaving = CleanupCount {
        messages: 1,
        files: 2,
        bytes: 3 << 20,
    };
    let kind = ImpactKind::Channels {
        opened: seen(&[(DISCUSSION, &[], &[MODERATOR, MEMBER])]),
        shortened: KeepChanges {
            total: 14,
            ..shorter(&[
                (SALON, (Forever, Forever), (Days30, Days7)),
                (ANNONCES, (Days365, Days7), (Days30, Days7)),
            ])
        },
        leaving,
    };
    named(1, kind)
}

#[test]
fn what_opens_and_what_is_kept_for_less_time_in_french() {
    let view = shown(LanguageChoice::Fr, both());
    assert_eq!(view.title, "« discussion » sera visible par plus de monde");
    let [opened, shortened] = &view.channels[..] else {
        panic!("two lists expected: {view:?}");
    };
    assert_eq!(opened.heading, None, "the title says it");
    assert_eq!(opened.leaving, None);
    assert_eq!(
        opened.rows,
        [row(
            "discussion",
            "Aujourd'hui : Admin seulement",
            "Ensuite : Modérateur, Membre"
        )]
    );
    assert_eq!(
        shortened.heading.as_deref(),
        Some("14 canaux seront gardés moins longtemps")
    );
    assert_eq!(
        shortened.rows,
        [
            row(
                "salon",
                "Aujourd'hui : fichiers toujours, messages toujours",
                "Ensuite : fichiers 30 jours, messages 7 jours"
            ),
            row(
                "annonces",
                "Aujourd'hui : fichiers 365 jours",
                "Ensuite : fichiers 30 jours"
            ),
        ]
    );
    assert_eq!(shortened.more.as_deref(), Some("et 12 autres canaux"));
    assert_eq!(
        shortened.leaving.as_deref(),
        Some("Supprimé tout de suite, environ : 1 message, 2 fichiers, 3 Mo.")
    );
}

#[test]
fn what_opens_and_what_is_kept_for_less_time_in_english() {
    let view = shown(LanguageChoice::En, both());
    assert_eq!(view.title, "“discussion” will be visible to more people");
    let [opened, shortened] = &view.channels[..] else {
        panic!("two lists expected: {view:?}");
    };
    assert_eq!(opened.rows[0].before, "Today: Admins only");
    assert_eq!(opened.rows[0].after, "Then: Modérateur, Membre");
    assert_eq!(
        shortened.heading.as_deref(),
        Some("14 channels will be kept for less time")
    );
    assert_eq!(
        shortened.rows[0].after,
        "Then: files 30 days, messages 7 days"
    );
    assert_eq!(shortened.more.as_deref(), Some("and 12 other channels"));
    assert_eq!(
        shortened.leaving.as_deref(),
        Some("Deleted at once, about: 1 message, 2 files, 3 MB.")
    );
    assert_eq!(view.agree, "Delete");
}

/// Nothing old enough: it is said too, rather than a count of zero.
#[test]
fn nothing_to_delete_is_said() {
    let change = [(SALON, (Forever, Forever), (Forever, Days365))];
    let impact = || shortening(1, &change, CleanupCount::default());
    for (language, expected) in [
        (LanguageChoice::Fr, "Rien n'est à supprimer tout de suite."),
        (LanguageChoice::En, "Nothing has to be deleted at once."),
    ] {
        let view = shown(language, impact());
        assert_eq!(view.channels[0].leaving.as_deref(), Some(expected));
    }
}

#[test]
fn a_deleted_role_in_both_languages() {
    let impact = || deleting(1, (MEMBER, 1), &[(SALON, &[MEMBER], &[])]);
    let french = shown(LanguageChoice::Fr, impact());
    assert_eq!(french.title, "Supprimer le rôle « Membre » ?");
    assert_eq!(french.lines, ["1 membre perd ce rôle."]);
    assert_eq!(
        french.channels[0].heading.as_deref(),
        Some("« salon » ne sera plus visible par certains")
    );
    let english = shown(LanguageChoice::En, impact());
    assert_eq!(english.title, "Delete the role “Membre”?");
    assert_eq!(english.lines, ["1 member loses this role."]);
    assert_eq!(
        english.channels[0].heading.as_deref(),
        Some("“salon” will no longer be visible to some")
    );
}
