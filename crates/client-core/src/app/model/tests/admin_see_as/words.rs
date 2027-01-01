//! Each reason of « Voir comme » (F610), in French and in English.

use super::*;
use crate::i18n::LanguageChoice;

const SERVER: SettingsScope = SettingsScope::Server;

fn roles(ids: &[u64]) -> RoleIds {
    RoleIds::new(ids.iter().map(|id| role_id(*id)).collect()).unwrap()
}

fn category(id: u64) -> SettingsScope {
    SettingsScope::Category {
        category_id: CategoryId::new(id).unwrap(),
    }
}

fn thanks(id: u64, from: SettingsScope) -> AccessAnswer {
    AccessAnswer::Yes(AccessGrant::Role {
        role_id: role_id(id),
        from,
    })
}

fn needs(ids: &[u64], from: SettingsScope) -> AccessAnswer {
    let roles = roles(ids);
    AccessAnswer::No(AccessLack::Roles { roles, from })
}

fn hidden(ids: &[u64], from: SettingsScope) -> AccessAnswer {
    let roles = roles(ids);
    AccessAnswer::No(AccessLack::Hidden { roles, from })
}

/// The page with these answers, to one action after another, in this language.
fn page_with(language: LanguageChoice, given: Vec<AccessAnswer>) -> SeeAsView {
    let mut harness = tab(AdminTab::Roles);
    // Chosen elsewhere: the page takes only its own actions.
    harness.intent(Intent::Admin(AdminIntent::Close));
    harness.intent(Intent::SetLanguage(language));
    harness.intent(Intent::Admin(AdminIntent::Open));
    let sent = act(&mut harness, AdminSeeAsIntent::Subject(role(HELPER)));
    let (_, chosen) = asked(&sent).expect("asked");
    let given = ChannelAction::ALL.into_iter().zip(given).collect();
    answer(&mut harness, chosen, explained(given));
    shown(&harness).expect("the page")
}

/// « Oui » or « Non » to each of them, then why.
fn said(language: LanguageChoice, given: Vec<AccessAnswer>) -> Vec<String> {
    let actions = page_with(language, given).actions.into_iter();
    actions
        .map(|action| {
            assert_eq!(action.allowed, matches!(&*action.answer, "Oui" | "Yes"));
            format!("{}. {}", action.answer, action.reason)
        })
        .collect()
}

/// Every kind of answer, each place a list may be set in.
fn kinds() -> Vec<AccessAnswer> {
    let here = SettingsScope::Channel {
        channel_id: channel(ANNONCES),
    };
    vec![
        AccessAnswer::Yes(AccessGrant::Admin),
        thanks(HELPER, category(1)),
        AccessAnswer::Yes(AccessGrant::Moved),
        needs(&[MODERATOR], SERVER),
        needs(&[HELPER, MODERATOR, MEMBER], here),
        needs(&[], SERVER),
        hidden(&[HELPER, MODERATOR], category(1)),
        hidden(&[], here),
        AccessAnswer::No(AccessLack::SwitchedOff),
    ]
}

#[test]
fn each_reason_in_french() {
    let expected = [
        "Oui. Un admin peut tout.",
        "Oui. Grâce à Aide, réglé dans la catégorie Jeux.",
        "Oui. Un modérateur l'a déplacé dans ce vocal.",
        "Non. Il faut Modérateur, réglé pour tout le serveur.",
        "Non. Il faut Aide, Modérateur ou Membre, réglé dans ce canal.",
        "Non. Admin seulement, réglé pour tout le serveur.",
        "Non. Ne voit pas le canal : il faut Aide ou Modérateur, réglé dans la catégorie Jeux.",
        "Non. Ne voit pas le canal : admin seulement, réglé dans ce canal.",
        "Non. La musique et les vidéos sont coupées sur tout le serveur.",
    ];
    assert_eq!(said(LanguageChoice::Fr, kinds()), expected);
}

#[test]
fn each_reason_in_english() {
    let expected = [
        "Yes. An admin may do everything.",
        "Yes. Thanks to Aide, set in the category Jeux.",
        "Yes. A moderator moved them into this voice channel.",
        "No. Needs Modérateur, set for the whole server.",
        "No. Needs Aide, Modérateur or Membre, set in this channel.",
        "No. Admins only, set for the whole server.",
        "No. Does not see the channel: needs Aide or Modérateur, set in the category Jeux.",
        "No. Does not see the channel: admins only, set in this channel.",
        "No. Music and videos are switched off for the whole server.",
    ];
    assert_eq!(said(LanguageChoice::En, kinds()), expected);
}

/// What the client does not know (any more) has a word, never a number.
#[test]
fn an_unknown_role_or_category_is_not_a_hole() {
    let answers = || vec![thanks(77, category(77)), needs(&[77, MEMBER], SERVER)];
    let french = said(LanguageChoice::Fr, answers());
    assert_eq!(
        french,
        [
            "Oui. Grâce à un autre rôle, réglé dans sa catégorie.",
            "Non. Il faut un autre rôle ou Membre, réglé pour tout le serveur.",
        ]
    );
    let english = said(LanguageChoice::En, answers());
    assert_eq!(
        english,
        [
            "Yes. Thanks to another role, set in its category.",
            "No. Needs another role or Membre, set for the whole server.",
        ]
    );
}

/// The ten actions, by the names of the settings (F605), in both languages.
#[test]
fn the_names_of_the_actions() {
    let french = [
        "Voir et rejoindre",
        "Écrire",
        "Réagir",
        "Envoyer des fichiers",
        "Mentionner tout le monde",
        "Parler",
        "Partager son écran",
        "Allumer sa webcam",
        "Lancer une musique ou une vidéo",
        "Contrôler celle des autres",
    ];
    let english = [
        "See and join",
        "Write",
        "React",
        "Send files",
        "Mention everyone",
        "Speak",
        "Share their screen",
        "Turn on their webcam",
        "Play music or a video",
        "Control what others play",
    ];
    for (language, expected) in [(LanguageChoice::Fr, french), (LanguageChoice::En, english)] {
        let all = ChannelAction::ALL.map(|_| AccessAnswer::Yes(AccessGrant::Admin));
        let actions = page_with(language, all.into()).actions.into_iter();
        let names: Vec<String> = actions.map(|action| action.name).collect();
        assert_eq!(names, expected);
    }
}
