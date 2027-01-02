//! Changes sorted out, without file or database.

use super::*;
use crate::channel_settings::fixtures::STARTING_DEFAULTS;
use crate::config::{diff, parse};

const BASE: &str = "config_version = 3\nname = \"S\"\nmax_users = 10\nadmins = []\n\
    [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n";

const A: &str = "[[channels]]\nid = 5\nname = \"a\"\ntype = \"text\"\n";
const B: &str = "[[channels]]\nid = 6\nname = \"b\"\ntype = \"text\"\n";
/// Two channels in a category.
const INSIDE: &str = "[[categories]]\nid = 2\nname = \"c\"\n\
    [[categories.channels]]\nid = 5\nname = \"a\"\ntype = \"text\"\n\
    [[categories.channels]]\nid = 6\nname = \"b\"\ntype = \"text\"\n";
const NEW: &str = "[[channels]]\nname = \"n\"\ntype = \"text\"\n";

fn text(blocks: &str) -> String {
    format!("{BASE}{STARTING_DEFAULTS}{blocks}")
}

fn doc(blocks: &str) -> ConfigDocument {
    parse(&text(blocks)).unwrap()
}

fn channel(id: u64) -> Ids {
    Ids {
        channels: [ChannelId::new(id).unwrap()].into(),
        ..Ids::default()
    }
}

/// What is left of the changes of a file, from `before` to `after`, on a server
/// that is `state`.
fn sifted(
    (before, after): (&str, &str),
    state: &str,
    (unwritten, gone): (&Ids, &Ids),
) -> Result<Sifted, InvalidConfig> {
    let (text, file) = (text(after), doc(after));
    let sieve = Sieve {
        text: &text,
        unwritten,
        gone,
    };
    sieve.sift(diff(&doc(before), &file), &file, &doc(state))
}

#[test]
fn what_the_file_never_identified_is_not_deleted() {
    let count = |blocks: &str, unwritten: &Ids| {
        let sifted = sifted((blocks, ""), blocks, (unwritten, &Ids::default())).unwrap();
        (sifted.changes.len(), sifted.kept.names)
    };
    // #a was never written with its identifier, #b was.
    let (left, kept) = count(&format!("{A}{B}"), &channel(5));
    assert_eq!((left, kept), (1, vec!["channel « a » (5)".to_owned()]));
    // In a category that goes: it stays with it.
    let (left, kept) = count(INSIDE, &channel(5));
    assert_eq!((left, kept.len()), (1, 2), "{kept:?}");
    assert_eq!(count(INSIDE, &Ids::default()), (3, Vec::new()));
}

/// The block of a channel that a client deleted is removed: there is nothing
/// left to delete, and above all not the channel that has its identifier now.
#[test]
fn what_is_gone_already_is_not_deleted_again() {
    let gone = Ids::of(&doc(INSIDE));
    let left = sifted((INSIDE, ""), "", (&Ids::default(), &gone)).unwrap();
    assert!(
        left.changes.is_empty() && left.kept.names.is_empty(),
        "{left:?}"
    );
    let other = A.replace("\"a\"", "\"autre\"");
    let left = sifted((A, ""), &other, (&channel(5), &channel(5))).unwrap();
    assert!(
        left.changes.is_empty() && left.kept.names.is_empty(),
        "{left:?}"
    );
}

/// Changed, the block of a deleted channel is refused, with its line; left as it
/// is, it does not prevent another change.
#[test]
fn a_change_of_what_a_client_deleted_is_refused() {
    let renamed = A.replace("\"a\"", "\"autre\"");
    let gone = channel(5);
    for state in ["", &A.replace("\"a\"", "\"du client\"")] {
        let error = sifted((A, &renamed), state, (&Ids::default(), &gone)).unwrap_err();
        assert!(error.message.contains("le canal 5"), "{error}");
        let line = text(&renamed).lines().position(|line| line == "id = 5");
        assert_eq!(
            error.line,
            line.and_then(|line| u32::try_from(line + 1).ok())
        );
    }
    let both = format!("{A}{B}");
    let other = both.replace("\"b\"", "\"autre\"");
    let left = sifted((&both, &other), B, (&Ids::default(), &gone)).unwrap();
    assert_eq!(left.changes.len(), 1);
}

/// The database would give the identifier of the deleted channel to the new one,
/// and the file would have it twice.
#[test]
fn nothing_is_created_next_to_the_block_of_a_deleted_channel() {
    let after = format!("{A}{NEW}");
    let (none, gone) = (Ids::default(), channel(5));
    let error = sifted((A, &after), "", (&none, &gone)).unwrap_err();
    assert!(error.message.contains("le canal 5"), "{error}");
    assert_eq!(
        sifted((A, NEW), "", (&none, &gone)).unwrap().changes.len(),
        1
    );
    // Given to another one already, it will not be given again.
    let left = sifted((A, &after), A, (&none, &gone)).unwrap();
    assert_eq!(left.changes.len(), 1);
}
