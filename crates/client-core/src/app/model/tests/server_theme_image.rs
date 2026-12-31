//! The background image of a server's theme in the model (F507, F509, X16):
//! asked only while its server is on screen, after a random wait if the theme
//! has just changed, kept, read back, and alone in memory.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ServerTheme, ThemeId};

use super::Harness;
use super::harness::Drawn;
use super::server_theme::{
    DEUX, UN, announce, answer, applied, asked, come_back, dark, give, lose, of_themes, on_un,
    parsed, toggle_ignored,
};
use super::storage::advance;
use crate::app::backdrop::BackdropPicture;
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::model::transfers::TransferEvent;
use crate::app::themes::PictureOf;
use crate::app::themes::samples::{SIDES, given, plain_png, prepared, theme_id};
use crate::app::themes::server::disk::{DiskChange, ImageLost};
use crate::app::themes::server::session::Fetched;
use crate::servers::ServerId;

fn png() -> Vec<u8> {
    plain_png(SIDES.0, SIDES.1, [1, 2, 3])
}

fn picture() -> BackdropPicture {
    BackdropPicture::new(png().into())
}

fn pictured(seed: u8) -> ServerTheme {
    given(seed, Some(&png()))
}

/// The end of the fetch of an image, then what the engine asks.
fn fetched(
    harness: &mut Harness,
    server: ServerId,
    theme: ThemeId,
    outcome: Fetched,
) -> Vec<Command> {
    let event = TransferEvent::ThemeImage {
        server,
        theme,
        outcome,
    };
    let mut commands = harness.model.transfer_event(event, &harness.states);
    commands.extend(harness.settle_themes());
    of_themes(commands)
}

fn is_fetch(commands: &[Command], server: ServerId, id: ThemeId) -> bool {
    matches!(commands, [Command::FetchThemeImage(order)]
        if order.server == server && order.theme == id)
}

fn is_cancel(commands: &[Command], server: ServerId, id: ThemeId) -> bool {
    matches!(commands, [Command::CancelThemeImage(at, theme)] if *at == server && *theme == id)
}

fn is_saved(commands: &[Command], with_image: bool) -> bool {
    matches!(commands, [Command::ServerThemeDisk(DiskChange::Save(_, _, image))]
        if image.is_some() == with_image)
}

fn shown_picture(harness: &Harness) -> Option<BackdropPicture> {
    harness.view().backdrop.picture
}

/// "Un" on screen with the theme `seed` and its image on its way.
fn asking(seed: u8) -> (Harness, ServerTheme) {
    let mut harness = on_un();
    harness.spread = Drawn(0.0);
    let theme = pictured(seed);
    let commands = give(&mut harness, UN, &theme);
    assert!(is_saved(&commands[..1], false));
    assert!(is_fetch(&commands[1..], UN, theme.id), "{commands:?}");
    (harness, theme)
}

/// F507, F509: the theme applies without its image, then with it, kept with
/// the copy; whatever prevents the image, the theme stays, and only a failure
/// of the network is tried again, in the next session.
#[test]
fn the_theme_applies_before_its_image_and_without_it() {
    for outcome in [Fetched::Whole(picture()), Fetched::Refused, Fetched::Failed] {
        let (mut harness, theme) = asking(1);
        assert_eq!(applied(&harness), parsed(&theme));
        assert_eq!(shown_picture(&harness), None);
        let saved = fetched(&mut harness, UN, theme.id, outcome.clone());
        assert_eq!(applied(&harness), parsed(&theme), "{outcome:?}");
        lose(&mut harness, UN);
        let back = of_themes(come_back(&mut harness, UN));
        match outcome {
            Fetched::Whole(picture) => {
                assert!(is_saved(&saved, true));
                assert_eq!(shown_picture(&harness), Some(picture));
                assert!(back.is_empty());
            }
            Fetched::Refused => {
                assert!(is_saved(&saved, false), "not asked at the next launch");
                assert!(back.is_empty());
            }
            Fetched::Failed => {
                assert!(saved.is_empty());
                assert!(is_fetch(&back, UN, theme.id));
            }
        }
    }
}

/// F509: the values are asked of every connected server, the image only of the
/// one on screen, at once when it is opened.
#[test]
fn an_image_is_asked_only_on_screen() {
    let mut harness = on_un();
    harness.connect_in_background(2, "Deux", Role::Member);
    let theme = pictured(1);
    let commands = give(&mut harness, DEUX, &theme);
    assert!(is_saved(&commands, false));
    assert!(harness.model.theme_image_due_in().is_none());
    let opened = of_themes(harness.intent(Intent::SelectServer(DEUX)));
    assert!(is_fetch(&opened, DEUX, theme.id), "{opened:?}");
    let left = of_themes(harness.intent(Intent::OpenHome));
    assert!(is_cancel(&left, DEUX, theme.id));
    let late = fetched(&mut harness, DEUX, theme.id, Fetched::Whole(picture()));
    assert!(late.is_empty(), "given up");
    let again = of_themes(harness.intent(Intent::SelectServer(DEUX)));
    assert!(is_fetch(&again, DEUX, theme.id));
}

/// F509: the theme changes live, its server on screen: the colors at once, the
/// image after a wait of 0 to 10 s.
#[test]
fn the_image_of_a_live_change_waits() {
    for (drawn, seconds) in [(0.25, 2.5), (0.999, 9.99)] {
        let mut harness = on_un();
        harness.spread = Drawn(drawn);
        let theme = pictured(1);
        assert!(is_saved(&give(&mut harness, UN, &theme), false));
        assert_eq!(applied(&harness), parsed(&theme));
        let wait = Duration::from_secs_f64(seconds);
        assert_eq!(harness.model.theme_image_due_in(), Some(wait));
        advance(&mut harness, wait - Duration::from_millis(1));
        assert!(harness.settle_themes().is_empty());
        advance(&mut harness, Duration::from_millis(1));
        assert_eq!(harness.model.theme_image_due_in(), Some(Duration::ZERO));
        assert!(is_fetch(&harness.settle_themes(), UN, theme.id));
        assert_eq!(harness.model.theme_image_due_in(), None);
    }
}

/// F509: no wait at the connection, where the theme does not change under the
/// eyes of anyone.
#[test]
fn no_wait_at_the_connection() {
    let mut harness = on_un();
    lose(&mut harness, UN);
    // Changed while out of line: the welcome says it.
    announce(&mut harness, UN, Some(theme_id(1)));
    let ticket = asked(UN, &of_themes(come_back(&mut harness, UN)));
    let commands = answer(&mut harness, UN, ticket, Ok(Some(pictured(1))));
    assert!(is_fetch(&commands[1..], UN, theme_id(1)));
}

/// F509: leaving the server, another change or "Ignore server themes" ends the
/// wait; coming back asks at once.
#[test]
fn a_wait_ends_when_it_makes_no_sense() {
    let waiting = || {
        let mut harness = on_un();
        give(&mut harness, UN, &pictured(1));
        assert!(harness.model.theme_image_due_in().is_some());
        harness
    };
    let mut harness = waiting();
    assert!(of_themes(harness.intent(Intent::OpenHome)).is_empty());
    assert_eq!(harness.model.theme_image_due_in(), None);
    let back = of_themes(harness.intent(Intent::SelectServer(UN)));
    assert!(is_fetch(&back, UN, theme_id(1)));

    let mut harness = waiting();
    assert!(toggle_ignored(&mut harness).is_empty());
    assert_eq!(harness.model.theme_image_due_in(), None);

    let mut harness = waiting();
    lose(&mut harness, UN);
    assert_eq!(harness.model.theme_image_due_in(), None);

    let mut harness = waiting();
    advance(&mut harness, Duration::from_secs(4));
    let ticket = asked(UN, &announce(&mut harness, UN, Some(theme_id(2))));
    assert_eq!(harness.model.theme_image_due_in(), None, "of the former");
    answer(&mut harness, UN, ticket, Ok(Some(pictured(2))));
    let whole = Some(Duration::from_secs(5));
    assert_eq!(harness.model.theme_image_due_in(), whole, "a new wait");

    // On its way, it stops too.
    let (mut harness, theme) = asking(1);
    let commands = announce(&mut harness, UN, Some(theme_id(2)));
    let (ask, cancel) = match commands.as_slice() {
        [ask @ Command::Ask { .. }, cancel] => (ask, cancel),
        other => panic!("{other:?}"),
    };
    asked(UN, std::slice::from_ref(ask));
    assert!(is_cancel(std::slice::from_ref(cancel), UN, theme.id));
    let late = fetched(&mut harness, UN, theme.id, Fetched::Whole(picture()));
    assert!(late.is_empty());
    assert_eq!(shown_picture(&harness), None);
}

/// F509, X16: one image in memory, that of the theme that applies; that of a
/// server comes back from the disk, read once, before the screen shows it.
#[test]
fn one_image_is_in_memory() {
    let (mut harness, theme) = asking(1);
    let night = prepared("Nuit", Some("a.png"));
    let images = |harness: &Harness| harness.model.themes.in_memory();
    let address = harness.model.slot(UN).unwrap().saved.address.clone();
    let of_server = [PictureOf::Server(address, theme.id)];
    fetched(&mut harness, UN, theme.id, Fetched::Whole(picture()));
    assert_eq!(images(&harness), of_server);

    // Imported from the settings, then written once they are closed.
    assert!(harness.model.theme_saved(&night, Ok(())).len() == 1);
    harness.settle_themes();
    assert_eq!(images(&harness), of_server);

    let home = of_themes(harness.intent(Intent::OpenHome));
    assert!(matches!(home.as_slice(), [Command::ReadThemePicture(id)] if *id == night.id()));
    assert_eq!(images(&harness), []);
    let read = night.picture.clone().unwrap();
    harness
        .model
        .theme_picture_read(night.id(), Ok(read.clone()));
    assert_eq!(shown_picture(&harness), Some(read));
    assert_eq!(images(&harness), [PictureOf::Imported(night.id())]);

    let back = of_themes(harness.intent(Intent::SelectServer(UN)));
    let [Command::ReadServerThemePicture(address, id)] = back.as_slice() else {
        panic!("{back:?}");
    };
    assert_eq!(images(&harness), []);
    assert!(harness.settle_themes().is_empty(), "read once");
    let read = picture();
    harness
        .model
        .server_theme_picture_read(address.clone(), *id, Ok(read.clone()));
    assert_eq!(shown_picture(&harness), Some(read));
    assert_eq!(images(&harness), of_server);
}

/// F509: the file of the copy is damaged or gone: the theme applies without
/// its image, asked again of the server.
#[test]
fn an_image_lost_on_the_disk_is_asked_again() {
    let (mut harness, theme) = asking(1);
    fetched(&mut harness, UN, theme.id, Fetched::Whole(picture()));
    harness.intent(Intent::OpenHome);
    let back = of_themes(harness.intent(Intent::SelectServer(UN)));
    let [Command::ReadServerThemePicture(address, id)] = back.as_slice() else {
        panic!("{back:?}");
    };
    let model = &mut harness.model;
    model.server_theme_picture_read(address.clone(), *id, Err(ImageLost));
    assert_eq!(applied(&harness), parsed(&theme));
    assert!(is_fetch(&harness.settle_themes(), UN, theme.id));
}

/// F509: two servers under the same identifier have each their image.
#[test]
fn two_servers_do_not_share_an_image() {
    let (mut harness, theme) = asking(1);
    fetched(&mut harness, UN, theme.id, Fetched::Whole(picture()));
    harness.connect_in_background(2, "Deux", Role::Member);
    harness.intent(Intent::OpenHome);
    give(&mut harness, DEUX, &theme);
    let opened = of_themes(harness.intent(Intent::SelectServer(DEUX)));
    assert!(is_fetch(&opened, DEUX, theme.id), "{opened:?}");
    assert_eq!(applied(&harness), parsed(&theme));
    assert_eq!(shown_picture(&harness), None);
}

/// F511: the settings over the server hide its theme and its image; both are
/// back when they close.
#[test]
fn the_settings_hide_the_image_too() {
    let (mut harness, theme) = asking(1);
    fetched(&mut harness, UN, theme.id, Fetched::Whole(picture()));
    harness.intent(Intent::OpenSettings);
    assert_eq!((applied(&harness), shown_picture(&harness)), (dark(), None));
    let closed = of_themes(harness.intent(Intent::Cancel));
    assert!(matches!(
        closed.as_slice(),
        [Command::ReadServerThemePicture(_, id)] if *id == theme.id
    ));
}
