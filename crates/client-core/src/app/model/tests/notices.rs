//! The information banner (F559): how long each kind stays, what comes back
//! after what, and when its time stops. The clock only moves by hand.

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ServerMessage, ServerMute};

use super::storage::{TestClock, advance};
use super::{BOB, Harness, ME, open_card, user};
use crate::app::intent::{AdminIntent, DesktopIntent, Intent};
use crate::app::view::AppView;
use crate::i18n::{Notice, NoticeKind};
use crate::servers::ServerId;

const A: ServerId = ServerId(1);
const MUTED: &str =
    "Un modérateur de « Un » a coupé votre micro : seul un modérateur peut le rétablir";
const COPIED: &str = "Lien d'invitation copié. Il ne contient ni mot de passe ni pseudo.";
const MOMENT: Duration = Duration::from_millis(1);

fn stopped_clock() -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Un", Role::Member);
    harness
}

fn tell(harness: &mut Harness, kind: NoticeKind, text: &str) {
    let text = text.into();
    harness.model.tell(Notice { kind, text });
}

/// The next screen, as the engine publishes it.
fn published(harness: &mut Harness) -> AppView {
    harness.model.next_view(&harness.states)
}

/// What the next screen says.
fn said(harness: &mut Harness) -> Option<String> {
    published(harness).said().map(str::to_owned)
}

/// The same, this much later.
fn said_after(harness: &mut Harness, wait: Duration) -> Option<String> {
    advance(harness, wait);
    said(harness)
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn muted(harness: &mut Harness) {
    let state = ServerMute::Muted;
    let user_id = user(ME);
    harness.message(A, ServerMessage::ServerMuteChanged { user_id, state });
}

/// F559: 2, 4 and 5 seconds, the engine being woken just then; an important
/// text stays until it is closed.
#[test]
fn each_kind_stays_its_time() {
    for (kind, lasts) in [
        (NoticeKind::Success, 2),
        (NoticeKind::Information, 4),
        (NoticeKind::Failure, 5),
    ] {
        let mut harness = stopped_clock();
        tell(&mut harness, kind, "dit");
        let shown = published(&mut harness).notice.expect("shown");
        assert_eq!((shown.kind, shown.text.as_str()), (kind, "dit"));
        assert_eq!(harness.model.notice_leaves_in(), Some(seconds(lasts)));
        assert_eq!(
            said_after(&mut harness, seconds(lasts) - MOMENT),
            some("dit")
        );
        assert_eq!(harness.model.notice_leaves_in(), Some(MOMENT));
        assert_eq!(said_after(&mut harness, MOMENT), None, "{kind:?}");
        assert_eq!(harness.model.notice_leaves_in(), None);
    }
    let mut harness = stopped_clock();
    muted(&mut harness);
    assert_eq!(said(&mut harness), some(MUTED));
    assert_eq!(harness.model.notice_leaves_in(), None);
    assert_eq!(said_after(&mut harness, seconds(3600)), some(MUTED));
    harness.close_notice();
    assert_eq!(said(&mut harness), None);
}

/// F559: a short text goes before an important one, which comes back once it
/// has left or is closed; an important one does not go before a short one.
#[test]
fn an_important_text_comes_back_after_a_short_one() {
    let mut harness = stopped_clock();
    muted(&mut harness);
    assert_eq!(said(&mut harness), some(MUTED));
    harness.intent(Intent::InviteCopied);
    assert_eq!(said(&mut harness), some(COPIED));
    assert_eq!(said_after(&mut harness, seconds(2)), some(MUTED));

    harness.intent(Intent::InviteCopied);
    assert_eq!(said(&mut harness), some(COPIED));
    harness.close_notice();
    assert_eq!(said(&mut harness), some(MUTED));
    harness.close_notice();

    harness.intent(Intent::InviteCopied);
    muted(&mut harness);
    assert_eq!(said(&mut harness), some(COPIED));
    assert_eq!(said_after(&mut harness, seconds(2)), some(MUTED));
}

/// F559: an important text that the short one makes false does not come back
/// after it, on that server only.
#[test]
fn a_text_no_longer_true_does_not_come_back() {
    let mut harness = stopped_clock();
    harness.connect(2, "Deux", Role::Member);
    let user_id = user(ME);
    let mute = |state| ServerMessage::ServerMuteChanged { user_id, state };
    harness.message(A, mute(ServerMute::Muted));
    harness.message(ServerId(2), mute(ServerMute::Muted));
    harness.message(A, mute(ServerMute::Unmuted));
    assert_ne!(said(&mut harness), some(MUTED));
    let other = MUTED.replace("Un »", "Deux »");
    assert_eq!(said_after(&mut harness, seconds(2)), some(&other));
    harness.close_notice();
    assert_eq!(said(&mut harness), None);

    let role = crate::state::role::fixtures::my_role;
    harness.message(A, role(Role::Admin));
    harness.message(A, role(Role::Member));
    harness.message(A, role(Role::Admin));
    assert!(said(&mut harness).is_some());
    assert_eq!(said_after(&mut harness, seconds(2)), None);
}

/// F559: a short text takes the place of the short one before it, which does
/// not come back, and has its whole time.
#[test]
fn a_short_text_replaces_the_one_before() {
    let mut harness = stopped_clock();
    tell(&mut harness, NoticeKind::Failure, "un");
    said(&mut harness);
    assert_eq!(said_after(&mut harness, seconds(1)), some("un"));
    tell(&mut harness, NoticeKind::Success, "deux");
    assert_eq!(said(&mut harness), some("deux"));
    assert_eq!(said_after(&mut harness, seconds(2) - MOMENT), some("deux"));
    assert_eq!(said_after(&mut harness, MOMENT), None);
}

/// F559: the important texts follow one another, the oldest first; the same one
/// is not to be closed twice.
#[test]
fn the_important_texts_follow_the_oldest_first() {
    let mut harness = stopped_clock();
    for text in ["un", "deux", "un", "trois"] {
        tell(&mut harness, NoticeKind::Important, text);
    }
    for text in ["un", "deux", "trois"] {
        assert_eq!(said(&mut harness), some(text));
        harness.close_notice();
    }
    assert_eq!(said(&mut harness), None);
    // Closed, it can be said again.
    tell(&mut harness, NoticeKind::Important, "un");
    assert_eq!(said(&mut harness), some("un"));
}

/// F559, X81: the time does not run while the window is behind, nor under
/// something drawn over the page; it goes on where it was.
#[test]
fn a_hidden_banner_does_not_run_out() {
    type Cover = (&'static str, Intent, Intent);
    let covers: [Cover; 2] = [
        (
            "window behind",
            Intent::Desktop(DesktopIntent::Foreground(false)),
            Intent::Desktop(DesktopIntent::Foreground(true)),
        ),
        ("panel over", Intent::OpenSettings, Intent::Cancel),
    ];
    for (what, hide, show) in covers {
        let mut harness = stopped_clock();
        tell(&mut harness, NoticeKind::Failure, "dit");
        said(&mut harness);
        advance(&mut harness, seconds(3));
        harness.intent(hide.clone());
        assert_eq!(said(&mut harness), some("dit"), "{what}");
        assert_eq!(harness.model.notice_leaves_in(), None, "{what}");
        assert_eq!(said_after(&mut harness, seconds(600)), some("dit"));
        harness.intent(show);
        assert_eq!(said(&mut harness), some("dit"), "{what}");
        assert_eq!(harness.model.notice_leaves_in(), Some(seconds(2)), "{what}");
        assert_eq!(said_after(&mut harness, seconds(2)), None, "{what}");

        // Said while hidden: its whole time once seen.
        harness.intent(hide);
        tell(&mut harness, NoticeKind::Success, "caché");
        said(&mut harness);
        assert_eq!(said_after(&mut harness, seconds(600)), some("caché"));
    }
}

/// F559: the pointer on the banner stops its time, which goes on where it was.
#[test]
fn the_pointer_stops_the_time() {
    let mut harness = stopped_clock();
    tell(&mut harness, NoticeKind::Information, "dit");
    said(&mut harness);
    advance(&mut harness, seconds(3));
    harness.intent(Intent::HoverNotice(true));
    assert_eq!(said(&mut harness), some("dit"));
    assert_eq!(said_after(&mut harness, seconds(600)), some("dit"));
    // One that takes its place under the pointer waits too.
    tell(&mut harness, NoticeKind::Success, "autre");
    said(&mut harness);
    assert_eq!(said_after(&mut harness, seconds(600)), some("autre"));
    harness.intent(Intent::HoverNotice(false));
    assert_eq!(said(&mut harness), some("autre"));
    assert_eq!(said_after(&mut harness, seconds(2) - MOMENT), some("autre"));
    assert_eq!(said_after(&mut harness, MOMENT), None);
}

/// F559: closed under the pointer, the banner never says that it left: the next
/// one has its time all the same.
#[test]
fn a_banner_closed_under_the_pointer_forgets_it() {
    let mut harness = stopped_clock();
    muted(&mut harness);
    harness.intent(Intent::HoverNotice(true));
    harness.close_notice();
    harness.intent(Intent::InviteCopied);
    assert_eq!(said(&mut harness), some(COPIED));
    assert_eq!(said_after(&mut harness, seconds(2)), None);
}

/// F559: "Close" on a text that has just left does not close the important one
/// that came back meanwhile, never read.
#[test]
fn closing_a_text_already_gone_closes_nothing_else() {
    let mut harness = stopped_clock();
    muted(&mut harness);
    harness.intent(Intent::InviteCopied);
    let copied = published(&mut harness).notice.expect("shown");
    assert_eq!(said_after(&mut harness, seconds(2)), some(MUTED));
    harness.intent(copied.dismiss);
    assert_eq!(said(&mut harness), some(MUTED));
}

/// F559, F575: the banner is in sight on the administration page, a card over
/// it included: its time runs.
#[test]
fn the_time_runs_on_the_administration_page() {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    for card in [false, true] {
        if card {
            harness.intent(open_card(BOB));
        }
        tell(&mut harness, NoticeKind::Success, "dit");
        assert_eq!(said(&mut harness), some("dit"));
        assert_eq!(said_after(&mut harness, seconds(2)), None, "{card}");
    }
}
