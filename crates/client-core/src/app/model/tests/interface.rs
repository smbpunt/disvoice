//! Onglet « Apparence » (F161, F162, F186) : thème et langue choisis,
//! enregistrés, appliqués tout de suite ; la langue et l'apparence du
//! système suivies tant que « Système » est choisi ; textes du modèle
//! dans la langue affichée (F187, F188).

use disvoice_protocol::Role;

use super::Harness;
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::{Appearance, InterfacePrefs, ThemeChoice};
use crate::app::view::{AppearanceView, ModalView, SettingsView};
use crate::i18n::{Lang, LanguageChoice};

fn appearance_tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => view,
            other => panic!("onglet apparence attendu, reçu {other:?}"),
        },
        other => panic!("page de réglages attendue, reçu {other:?}"),
    }
}

fn open_appearance(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
}

fn saved(commands: &[Command]) -> Option<InterfacePrefs> {
    match commands {
        [Command::SaveInterface(prefs)] => Some(*prefs),
        _ => None,
    }
}

/// F186 : « Système » suit la langue du système, donnée au lancement ; un
/// choix l'emporte et est enregistré ; le système ne le change plus.
#[test]
fn the_language_follows_the_system_until_chosen() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().lang, Lang::Fr);
    harness.model.system_language("en-US");
    assert_eq!(harness.view().lang, Lang::En);
    let commands = harness.intent(Intent::SetLanguage(LanguageChoice::Fr));
    let prefs = saved(&commands).expect("réglages d'interface enregistrés");
    assert_eq!(prefs.language, LanguageChoice::Fr);
    assert_eq!(harness.view().lang, Lang::Fr);
    harness.model.system_language("de-DE");
    assert_eq!(harness.view().lang, Lang::Fr);
    assert!(
        harness
            .intent(Intent::SetLanguage(LanguageChoice::Fr))
            .is_empty(),
        "même choix : rien à enregistrer"
    );
}

/// F161, F162 : « Système » suit l'apparence du système et ses
/// changements ; « Clair » ou « Sombre » l'emportent et sont enregistrés.
#[test]
fn the_theme_follows_the_system_until_chosen() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().appearance, Appearance::Dark);
    harness.intent(Intent::SystemAppearance(Appearance::Light));
    assert_eq!(harness.view().appearance, Appearance::Light);
    let commands = harness.intent(Intent::SetTheme(ThemeChoice::Dark));
    let prefs = saved(&commands).expect("réglages d'interface enregistrés");
    assert_eq!(prefs.theme, ThemeChoice::Dark);
    assert_eq!(harness.view().appearance, Appearance::Dark);
    harness.intent(Intent::SystemAppearance(Appearance::Light));
    assert_eq!(harness.view().appearance, Appearance::Dark);
    harness.intent(Intent::SetTheme(ThemeChoice::System));
    assert_eq!(harness.view().appearance, Appearance::Light);
}

/// F162 : l'apparence du système est donnée au lancement ; avec
/// « Système », la première vue est déjà claire en clair, sans passer par
/// le sombre par défaut.
#[test]
fn the_first_view_uses_the_launch_appearance() {
    let mut harness = Harness::new();
    let prefs = InterfacePrefs::default();
    assert_eq!(prefs.theme, ThemeChoice::System);
    harness
        .model
        .set_interface(prefs, "fr-FR", Appearance::Light);
    assert_eq!(harness.view().appearance, Appearance::Light);
}

/// F161, F186 : l'onglet montre « Thème » et « Langue » avec leurs choix,
/// le choix actuel marqué ; un clic change le choix.
#[test]
fn the_appearance_tab_shows_both_choices() {
    let mut harness = Harness::new();
    open_appearance(&mut harness);
    let tab = appearance_tab(&harness);
    assert_eq!(tab.title, "Apparence");
    assert_eq!(tab.theme_title, "Thème");
    assert_eq!(tab.language_title, "Langue");
    let labels = |options: &[crate::app::view::AppearanceOption]| {
        options
            .iter()
            .map(|option| (option.label.clone(), option.selected))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&tab.themes),
        [
            ("Système".to_owned(), true),
            ("Clair".to_owned(), false),
            ("Sombre".to_owned(), false)
        ]
    );
    assert_eq!(
        labels(&tab.languages),
        [
            ("Système".to_owned(), true),
            ("Français".to_owned(), false),
            ("English".to_owned(), false)
        ]
    );
    harness.intent(tab.themes[1].intent.clone());
    assert!(appearance_tab(&harness).themes[1].selected);
}

/// F187 : changer de langue change les textes de la vue tout de suite,
/// sans relancer : l'onglet ouvert, ses choix, le rôle du serveur affiché.
#[test]
fn switching_language_changes_the_view_without_restart() {
    let mut harness = Harness::new();
    harness.connect(1, "Repaire", Role::Member);
    assert_eq!(harness.server_view().role, "membre");
    open_appearance(&mut harness);
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    let tab = appearance_tab(&harness);
    assert_eq!(tab.title, "Appearance");
    assert_eq!(tab.theme_title, "Theme");
    assert_eq!(tab.themes[1].label, "Light");
    assert_eq!(tab.languages[1].label, "Français");
    assert_eq!(
        SettingsTab::Audio.text(harness.view().lang),
        "Audio and mic"
    );
    harness.intent(Intent::Cancel);
    assert_eq!(harness.server_view().role, "member");
    harness.model.system_language("fr_CA.UTF-8");
    assert_eq!(
        harness.server_view().role,
        "member",
        "choix « English » gardé"
    );
    harness.intent(Intent::SetLanguage(LanguageChoice::System));
    assert_eq!(harness.server_view().role, "membre");
}

/// F188 : un message du modèle est écrit dans la langue affichée.
#[test]
fn model_messages_use_the_displayed_language() {
    let mut harness = Harness::new();
    harness.model.system_language("en-GB");
    harness.intent(Intent::OpenInvite("disvoice://tronqué".into()));
    let notice = harness.view().notice.expect("lien refusé");
    assert!(notice.starts_with("Invalid invite link: "), "{notice}");
    harness.intent(Intent::SetLanguage(LanguageChoice::Fr));
    harness.intent(Intent::OpenInvite("disvoice://tronqué".into()));
    let notice = harness.view().notice.expect("lien refusé");
    assert!(
        notice.starts_with("Lien d'invitation invalide : "),
        "{notice}"
    );
}
