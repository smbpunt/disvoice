//! What starts the grid of the "GIF" tab again: an import, or the return of its
//! server (F579, F588); never under a name being typed.

use std::time::Duration;

use disvoice_protocol::UploadId;

use super::super::super::Harness;
use super::super::super::attach::{prepared, requests};
use super::super::super::pins::SERVER;
use super::super::admin::{requests_sent, tab};
use super::super::{answer, asked, cursors, fetched, gif_id};
use super::{answered, armed, library, names, page, pencil, press, request, search};
use crate::app::command::Command;
use crate::app::intent::{Field, GifIntent, Intent};
use crate::app::model::attach::PrepareFor;
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::FetchPart;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

fn status(harness: &mut Harness, status: ConnectionStatus) -> Vec<Command> {
    harness.event(SERVER, ServerEventKind::Status(status))
}

fn away(harness: &mut Harness) {
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    status(harness, lost);
}

/// The server is back; what is asked then.
fn back(harness: &mut Harness) -> Vec<Command> {
    let mut commands = harness.event(SERVER, ServerEventKind::Synchronized);
    commands.extend(status(harness, ConnectionStatus::Connected));
    commands
}

/// A GIF of an import enters the library; the effects of the last answer.
fn import(harness: &mut Harness) -> Vec<Command> {
    let paths = vec!["/g/neuf.gif".into()];
    let file = requests(&harness.intent(Intent::Gifs(GifIntent::Import(paths)))).remove(0);
    prepared(harness, &file, 2_048);
    let PrepareFor::GifImport { batch: send, .. } = file.target else {
        panic!("{:?}", file.target);
    };
    let begun = TransferEvent::Begun {
        server: SERVER,
        send,
        index: 0,
        upload: UploadId::new(11).unwrap(),
    };
    harness.model.transfer_event(begun, &harness.states);
    let sent = TransferEvent::Sent { send, index: 0 };
    let commands = harness.model.transfer_event(sent, &harness.states);
    let (_, purpose) = request(&commands);
    answered(harness, purpose, Ok(()))
}

/// F588: an import starts the grid again with its search; not under a name
/// being typed, which it would take away: once that one is done. The cross
/// forgets the results in one press (F571).
#[test]
fn an_import_waits_for_the_end_of_a_name() {
    let mut harness = library(&["a", "b"], None);
    let commands = import(&mut harness);
    assert_eq!(cursors(&commands), [None]);
    assert_eq!(asked(&commands)[0].1.as_deref(), Some("chat"));
    let cross = tab(&harness).clear_imports.expect("the cross");
    harness.intent(cross.intent);
    assert!(tab(&harness).imports.is_empty());

    let leaves: [fn(&mut Harness) -> Vec<Command>; 2] = [
        |harness| harness.intent(Intent::Cancel),
        |harness| {
            let (_, purpose) = request(&harness.intent(Intent::Submit(Field::Rename)));
            answered(harness, purpose, Ok(()))
        },
    ];
    for leave in leaves {
        let mut harness = library(&["a", "b"], None);
        pencil(&mut harness, "a");
        assert!(asked(&import(&mut harness)).is_empty());
        harness.intent(Intent::Edit(Field::Rename, "matou".into()));
        assert_eq!(names(&harness), ["chat a", "chat b"]);
        assert_eq!(cursors(&leave(&mut harness)), [None]);
    }
}

/// F579: the server away, the grid and the name typed stay, nothing leaves;
/// back, the grid is read again, once the name is done.
#[test]
fn the_grid_stays_during_a_cut() {
    for naming in [false, true] {
        let mut harness = library(&["a", "b"], Some("p2"));
        if naming {
            pencil(&mut harness, "a");
            harness.intent(Intent::Edit(Field::Rename, "matou".into()));
        }
        away(&mut harness);
        assert_eq!(names(&harness), ["chat a", "chat b"]);
        assert!(press(&mut harness, "b").is_empty());
        assert_eq!(armed(&harness), 0);
        let mut sent = harness.intent(Intent::Gifs(GifIntent::More));
        sent.extend(harness.intent(Intent::Submit(Field::Rename)));
        assert!(asked(&sent).is_empty() && requests_sent(&sent).is_empty());
        let read = back(&mut harness);
        let text = harness.view().renaming.map(|name| name.field.text);
        assert_eq!(text.as_deref(), naming.then_some("matou"));
        let again = if naming {
            assert!(asked(&read).is_empty());
            harness.intent(Intent::Cancel)
        } else {
            read
        };
        assert_eq!(cursors(&again), [None]);
        assert_eq!(asked(&again)[0].1.as_deref(), Some("chat"));
    }
}

/// Closed by the scroll, a name left as it was lets the import show at once.
#[test]
fn a_name_scrolled_away_lets_the_import_show() {
    let mut harness = library(&["a", "b"], None);
    pencil(&mut harness, "a");
    import(&mut harness);
    let commands = harness.intent(Intent::Gifs(GifIntent::Near(vec![gif_id("b")])));
    assert_eq!(cursors(&commands), [None]);
}

/// F579: scrolled away during a cut, the name typed stays.
#[test]
fn a_scroll_during_a_cut_keeps_the_name() {
    let mut harness = library(&["a", "b"], None);
    pencil(&mut harness, "a");
    harness.intent(Intent::Edit(Field::Rename, "matou".into()));
    away(&mut harness);
    harness.intent(Intent::Gifs(GifIntent::Near(vec![gif_id("b")])));
    let text = harness.view().renaming.map(|name| name.field.text);
    assert_eq!(text.as_deref(), Some("matou"));
}

/// A thumbnail the cut stopped is asked again at the return.
#[test]
fn a_thumbnail_cut_is_asked_again() {
    let mut harness = library(&["a"], None);
    away(&mut harness);
    let failed = TransferEvent::GifFetchFailed {
        server: SERVER,
        gif: gif_id("a"),
        part: FetchPart::Thumbnail,
    };
    harness.model.transfer_event(failed, &harness.states);
    let read = back(&mut harness);
    let commands = answer(&mut harness, asked(&read)[0].0, page(&["a"]), None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["a"]);
}

/// F579: a search typed during the cut leaves at the return.
#[test]
fn a_search_typed_during_a_cut_leaves_at_the_return() {
    let mut harness = library(&["a"], None);
    away(&mut harness);
    assert!(search(&mut harness, "chien").is_empty());
    assert_eq!(names(&harness), ["chat a"]);
    let read = back(&mut harness);
    assert_eq!(asked(&read)[0].1.as_deref(), Some("chien"));
}
