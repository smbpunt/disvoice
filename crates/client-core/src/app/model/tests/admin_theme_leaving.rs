//! A theme being given to a server (F506) while one goes elsewhere, without a
//! network: the menu closed, another server on screen, the connection cut, the
//! right lost, the server left. Nothing stays blocked, and nothing is said at
//! another server.

use crate::state::Role;
use disvoice_protocol::ErrorCode;

use super::admin_theme::{accept, act, notice, offer, open, role, tab};
use super::admin_theme_sending::{answer, receive, refused, set, upload_id, uploaded};
use super::server_theme::{DEUX, UN, announce, come_back, lose, on_un};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ServerThemeIntent};
use crate::app::themes::samples::theme_id;
use crate::app::view::ThemeNoticeTone;
use crate::servers::RequestError;

/// The menu closed during the sending, it goes on; how it ended waits there,
/// and nothing is said at the server on screen meanwhile.
#[test]
fn a_sending_goes_on_with_the_menu_closed() {
    let mut harness = on_un();
    harness.connect(2, "Deux", Role::Admin);
    open(&mut harness);
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    harness.intent(Intent::Cancel);
    assert_eq!(tab(&harness), None);
    harness.intent(Intent::SelectServer(DEUX));
    open(&mut harness);
    let commands = receive(&mut harness, send, upload_id(1));
    let purpose = set(&commands, Some(upload_id(1)));
    answer(&mut harness, purpose, refused(ErrorCode::InvalidTheme));
    assert_eq!(tab(&harness).unwrap().notice, None);
    assert_eq!(harness.view().notice, None);

    harness.model.close_panel();
    harness.intent(Intent::SelectServer(UN));
    open(&mut harness);
    assert_eq!(notice(&harness).tone, ThemeNoticeTone::Failure);
    // Seen, it goes with the menu, and so does the image the server keeps.
    harness.model.close_panel();
    let commands = harness.settle_themes();
    assert!(matches!(
        commands.as_slice(),
        [Command::CancelUploads { .. }]
    ));
    open(&mut harness);
    assert_eq!(tab(&harness).unwrap().notice, None);
}

/// The connection cut during the request: nobody knows, and it is said; the
/// image went with the session, it is sent again.
#[test]
fn a_cut_connection_blocks_nothing() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let commands = receive(&mut harness, send, upload_id(1));
    let purpose = set(&commands, Some(upload_id(1)));
    lose(&mut harness, UN);
    answer(&mut harness, purpose, Err(RequestError::Interrupted));
    come_back(&mut harness, UN);
    if tab(&harness).is_none() {
        open(&mut harness);
    }
    let said = notice(&harness);
    assert!(said.text.contains("peut-être"), "{}", said.text);
    uploaded(&accept(&mut harness));
}

/// F506: the right lost during the sending, the upload is cancelled and
/// neither its end nor a late answer brings anything back.
#[test]
fn a_demotion_stops_the_sending() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let commands = role(&mut harness, Role::Member);
    assert!(
        commands.iter().any(
            |command| matches!(command, Command::CancelUploads { send: stopped, .. }
                if *stopped == send)
        ),
        "{commands:?}"
    );
    let late = answer(&mut harness, Purpose::ServerTheme(1), Ok(()));
    assert!(late.is_empty());
    assert!(harness.model.admin_themes.get(UN).is_none());
}

/// An answer to a former request changes nothing to the one in progress.
#[test]
fn a_stale_answer_is_dropped() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    let commands = accept(&mut harness);
    let purpose = set(&commands, None);
    answer(&mut harness, Purpose::ServerTheme(0), Ok(()));
    assert!(!tab(&harness).unwrap().choosable, "still awaited");
    answer(&mut harness, purpose, Ok(()));
    assert!(tab(&harness).unwrap().choosable);
}

/// Another file chosen, or the server removed from the list: the image the
/// server keeps is cancelled.
#[test]
fn a_theme_given_up_leaves_nothing_at_the_server() {
    for removed in [false, true] {
        let mut harness = on_un();
        open(&mut harness);
        offer(&mut harness, "Alpha", Some("fond.png"));
        let commands = accept(&mut harness);
        let send = uploaded(&commands);
        let commands = receive(&mut harness, send, upload_id(1));
        let purpose = set(&commands, Some(upload_id(1)));
        if removed {
            // What the server says then waits in the tab, with the image.
            harness.model.close_panel();
        }
        answer(&mut harness, purpose, refused(ErrorCode::InvalidTheme));
        let commands = if removed {
            harness.intent(Intent::RemoveServer(UN));
            harness.intent(Intent::ConfirmRemoveServer)
        } else {
            act(
                &mut harness,
                ServerThemeIntent::Choose(UN, "autre.toml".into()),
            )
        };
        let cancelled = commands.iter().any(|command| {
            matches!(command, Command::CancelUploads { uploads, .. }
                if *uploads == [upload_id(1)])
        });
        assert!(cancelled, "removed: {removed}, {commands:?}");
    }
}

/// The image of a theme that waits for a removal goes with the session too.
#[test]
fn a_waiting_theme_sends_its_image_again_after_a_cut() {
    let mut harness = on_un();
    open(&mut harness);
    announce(&mut harness, UN, Some(theme_id(9)));
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let commands = receive(&mut harness, send, upload_id(1));
    let purpose = set(&commands, Some(upload_id(1)));
    answer(&mut harness, purpose, refused(ErrorCode::InvalidTheme));
    let commands = act(&mut harness, ServerThemeIntent::Remove);
    let removal = match commands.as_slice() {
        [
            Command::Request {
                purpose: purpose @ Purpose::ServerTheme(_),
                ..
            },
        ] => purpose.clone(),
        other => panic!("one removal expected: {other:?}"),
    };
    lose(&mut harness, UN);
    answer(&mut harness, removal, Err(RequestError::Interrupted));
    come_back(&mut harness, UN);
    if tab(&harness).is_none() {
        open(&mut harness);
    }
    act(&mut harness, ServerThemeIntent::Dismiss);
    uploaded(&accept(&mut harness));
}
