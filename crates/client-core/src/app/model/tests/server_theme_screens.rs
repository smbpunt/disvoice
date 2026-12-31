//! Which theme applies, screen by screen (F508, F510, F511): that of the
//! server on screen, whatever is open over it, and never on "Home", on "Your
//! servers" nor in the settings.

use crate::state::Role;
use disvoice_protocol::ServerTheme;
use disvoice_theme::{ColorKey, Rgb};

use super::Harness;
use super::member_card::open_card;
use super::server_theme::{
    DEUX, UN, announce, answer, applied, asked, come_back, dark, give, lose, on_un, parsed,
    toggle_ignored,
};
use super::share::{A, in_voice, launcher};
use crate::app::ServerMenuItem;
use crate::app::command::Command;
use crate::app::intent::{
    AdminIntent, DirectIntent, Intent, LauncherIntent, LauncherTab, SettingsTab,
};
use crate::app::interface_prefs::{InterfacePrefs, ServerThemes};
use crate::app::model::Screen;
use crate::app::panels::Panel;
use crate::app::themes::samples::{given, invisible, plain_png};
use crate::app::themes::server::disk::DiskChange;
use crate::app::themes::shown::themed_server;
use crate::app::view::{MainView, ModalView, SettingsView};
use crate::servers::{ServerEventKind, VoiceStatus};

/// The rule alone, on every screen, under every panel.
#[test]
fn the_rule_reads_the_screen_the_panel_and_the_box() {
    let mut harness = on_un();
    let mut panel = |open: Intent| {
        harness.intent(open);
        let panel = harness.model.panel.take();
        panel.expect("a panel")
    };
    let settings = panel(Intent::OpenSettings);
    let over = [
        panel(Intent::Admin(AdminIntent::Open)),
        panel(Intent::OpenAdminToken),
        panel(open_card(2)),
        panel(Intent::Direct(DirectIntent::NewConversation)),
    ];
    assert!(matches!(
        over,
        [
            Panel::Admin(_),
            Panel::Token(_),
            Panel::MemberCard(_),
            Panel::Group(_)
        ]
    ));
    let on = Screen::Server(UN);
    for panel in over.iter().map(Some).chain([None]) {
        assert_eq!(themed_server(on, panel, ServerThemes::Followed), Some(UN));
        assert_eq!(themed_server(on, panel, ServerThemes::Ignored), None);
        for screen in [Screen::Home, Screen::Servers] {
            assert_eq!(themed_server(screen, panel, ServerThemes::Followed), None);
        }
    }
    for screen in [on, Screen::Home, Screen::Servers] {
        for themes in [ServerThemes::Followed, ServerThemes::Ignored] {
            assert_eq!(themed_server(screen, Some(&settings), themes), None);
        }
    }
}

/// F508: the theme goes with the server on screen, one by one; a server that
/// has none is shown with that of the member.
#[test]
fn each_server_shows_its_own_theme() {
    let mut harness = on_un();
    harness.connect_in_background(2, "Deux", Role::Member);
    harness.connect_in_background(3, "Trois", Role::Member);
    let (first, second) = (given(1, None), given(2, None));
    give(&mut harness, UN, &first);
    give(&mut harness, DEUX, &second);
    let trois = crate::servers::ServerId(3);
    for (server, theme) in [
        (UN, parsed(&first)),
        (DEUX, parsed(&second)),
        (trois, dark()),
        (UN, parsed(&first)),
    ] {
        harness.intent(Intent::SelectServer(server));
        assert_eq!(applied(&harness), theme, "{server:?}");
        harness.intent(Intent::OpenServers);
        assert_eq!(applied(&harness), dark());
        harness.intent(Intent::OpenHome);
        assert_eq!(applied(&harness), dark());
    }
}

/// F508: what opens over the server, or beside it, keeps its theme.
#[test]
fn what_opens_over_the_server_keeps_its_theme() {
    let mut harness = on_un();
    let theme = given(1, None);
    give(&mut harness, UN, &theme);
    for open in [
        Intent::Admin(AdminIntent::Open),
        Intent::OpenAdminToken,
        open_card(2),
        Intent::Direct(DirectIntent::NewConversation),
        Intent::RemoveServer(UN),
        Intent::OpenAddServer,
        ServerMenuItem::ServerPhoto.intent(UN),
    ] {
        harness.intent(open.clone());
        assert!(harness.view().modal.is_some(), "{open:?}");
        assert_eq!(applied(&harness), parsed(&theme), "{open:?}");
        harness.intent(Intent::Cancel);
        assert_eq!(harness.view().modal, None, "{open:?}");
        harness.model.panel = None;
    }
    harness.intent(Intent::ToggleServerMenu);
    assert_eq!(applied(&harness), parsed(&theme));
}

/// F508: a call going on elsewhere does not decide: the theme is that of the
/// server on screen, in the call view and in the launcher too.
#[test]
fn a_call_on_another_server_changes_nothing() {
    let mut harness = in_voice(Role::Admin);
    let theme = given(1, None);
    give(&mut harness, A, &theme);
    assert_eq!(applied(&harness), parsed(&theme));
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Windows));
    assert!(harness.model.launcher.is_some());
    assert_eq!(applied(&harness), parsed(&theme));
    launcher(&mut harness, LauncherIntent::Close);

    harness.connect_in_background(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(DEUX));
    assert!(harness.view().call.is_some(), "the call goes on");
    assert_eq!(applied(&harness), dark());
    harness.intent(Intent::OpenHome);
    assert_eq!(applied(&harness), dark());
    harness.event(A, ServerEventKind::Voice(VoiceStatus::Left));
    assert_eq!(applied(&harness), dark());
    harness.intent(Intent::OpenCall);
    harness.intent(Intent::SelectServer(A));
    assert_eq!(applied(&harness), parsed(&theme));
}

/// A theme not a text of which can be read.
fn unreadable(seed: u8) -> ServerTheme {
    let image = plain_png(64, 36, [0; 3]);
    let theme = invisible(seed, Some(&image));
    let colors = parsed(&theme).colors;
    for key in ColorKey::ALL {
        assert_eq!(colors.get(key).rgb, Rgb::new(0, 0, 0), "{key:?}");
    }
    theme
}

/// The screen is drawn with the theme of the member, without any image.
#[track_caller]
fn readable(harness: &Harness, what: &str) {
    assert_eq!(applied(harness), dark(), "{what}");
    assert_eq!(harness.view().backdrop.picture, None, "{what}");
}

/// F511: whatever a server gives, and whenever, "Home" at launch and "Your
/// servers" stay readable: here every text of its theme is invisible.
#[test]
fn the_home_never_takes_the_theme_of_a_server() {
    let first = unreadable(1);
    let mut harness = Harness::new();
    // A copy kept from the last launch.
    let mut before = on_un();
    let saved = give(&mut before, UN, &first);
    let Some(Command::ServerThemeDisk(DiskChange::Save(address, copy, _))) = saved.first() else {
        panic!("{saved:?}");
    };
    harness
        .model
        .themes
        .servers
        .put(address.clone(), copy.clone());

    readable(&harness, "at launch");
    harness.connect_in_background(1, "Un", Role::Member);
    readable(&harness, "connected");
    let ticket = asked(UN, &announce(&mut harness, UN, Some(unreadable(2).id)));
    answer(&mut harness, UN, ticket, Ok(Some(unreadable(2))));
    readable(&harness, "changed live");
    lose(&mut harness, UN);
    readable(&harness, "cut");
    come_back(&mut harness, UN);
    readable(&harness, "connected again");
    harness.intent(Intent::OpenServers);
    readable(&harness, "Your servers");
    harness.intent(Intent::SelectServer(UN));
    assert_eq!(applied(&harness), parsed(&unreadable(2)), "not vacuous");
    harness.intent(Intent::OpenHome);
    readable(&harness, "back from the server");
    assert!(matches!(harness.view().main, MainView::Home(_)));
}

/// F511: the settings open over the server stay readable on every tab, the
/// "Appearance" menu included, through a reconnection and a live change; from
/// there, "Ignore server themes" gives the server back its texts.
#[test]
fn the_settings_never_take_the_theme_of_a_server() {
    let mut harness = on_un();
    give(&mut harness, UN, &unreadable(1));
    assert_eq!(applied(&harness), parsed(&unreadable(1)), "not vacuous");

    harness.intent(Intent::OpenSettings);
    for tab in SettingsTab::ALL {
        harness.intent(Intent::ShowSettingsTab(tab));
        readable(&harness, "a tab");
    }
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    lose(&mut harness, UN);
    readable(&harness, "cut");
    come_back(&mut harness, UN);
    readable(&harness, "connected again");
    let change = announce(&mut harness, UN, Some(unreadable(2).id));
    readable(&harness, "a change announced");
    let ticket = asked(UN, &change[..1]);
    answer(&mut harness, UN, ticket, Ok(Some(unreadable(2))));
    readable(&harness, "a change received");

    let Some(ModalView::Settings(settings)) = harness.view().modal else {
        panic!("the settings are open");
    };
    let SettingsView::Appearance(tab) = *settings else {
        panic!("the Appearance tab is shown");
    };
    harness.intent(tab.theme.opening().expect("the menu of the themes"));
    readable(&harness, "the menu open");
    harness.intent(Intent::Cancel);
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
    assert_eq!(applied(&harness), parsed(&unreadable(2)));

    toggle_ignored(&mut harness);
    readable(&harness, "ignored, on the server");
    assert_eq!(harness.model.selected(), Some(UN));
    assert_ne!(harness.model.interface, InterfacePrefs::default());
}
