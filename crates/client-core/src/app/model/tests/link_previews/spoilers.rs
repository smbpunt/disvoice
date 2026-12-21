//! F393: a preview whose link is in a spoiler shows only once that spoiler
//! is revealed, by the same click; a link not found keeps it hidden while
//! a spoiler of the message is not revealed; without formatting there is
//! no spoiler (A8).

use disvoice_protocol::{ChannelFormatting, ServerMessage};

use super::super::{ANNONCES, DISCUSSION, channel, message_id};
use super::{Harness, SERVER, URL, visible, with_preview};
use crate::app::intent::Intent;

fn reveal(harness: &mut Harness, rank: usize) {
    harness.intent(Intent::RevealSpoiler(message_id(10), rank));
}

#[test]
fn the_spoiler_of_the_link_hides_its_preview_until_revealed() {
    let mut harness = with_preview(&format!("regarde ||{URL}||"));
    assert!(!visible(&harness), "neither title, nor picture, nor host");
    reveal(&mut harness, 0);
    assert!(visible(&harness));
}

#[test]
fn only_the_spoiler_of_the_link_counts() {
    let mut harness = with_preview(&format!("||avant|| puis ||{URL}|| et ||après||"));
    reveal(&mut harness, 0);
    reveal(&mut harness, 2);
    assert!(!visible(&harness));
    reveal(&mut harness, 1);
    assert!(visible(&harness));
}

#[test]
fn a_link_outside_any_spoiler_shows_its_preview_at_once() {
    let harness = with_preview(&format!("{URL} et ||un secret||"));
    assert!(visible(&harness));
}

/// A11: the client does not find the preview's link as the first link of
/// its document: the preview waits for every spoiler of the message.
#[test]
fn a_link_not_found_waits_for_every_spoiler() {
    let mut harness = with_preview("https://autre.fr et ||un|| ||deux||");
    assert!(!visible(&harness));
    reveal(&mut harness, 1);
    assert!(!visible(&harness));
    reveal(&mut harness, 0);
    assert!(visible(&harness));
    let harness = with_preview("https://autre.fr sans secret");
    assert!(visible(&harness));
}

/// F193: the reveal is forgotten when the place changes; the preview hides
/// again.
#[test]
fn a_change_of_place_hides_it_again() {
    let mut harness = with_preview(&format!("||{URL}||"));
    reveal(&mut harness, 0);
    assert!(visible(&harness));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert!(!visible(&harness));
}

/// A8: in a channel without formatting there is no spoiler: the preview
/// shows, markers or not.
#[test]
fn without_formatting_no_spoiler_hides_it() {
    let mut harness = with_preview(&format!("||{URL}||"));
    let state = harness.states.servers.get(&SERVER).expect("server");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.formatting = ChannelFormatting::Disabled;
        }
    }
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    assert!(visible(&harness));
}
