//! Between the web component and the rules: reads the messages of the page,
//! gives it its video once, and judges what it wants to open. Without a system
//! call; every call comes from the thread of the interface.

use std::cell::Cell;
use std::time::{Duration, Instant};

use disvoice_client_core::player::{
    PageMessage, PlayerEvent, PlayerEvents, PlayerFault, PlayerSetup,
};

use super::address::{self, PAGE_ADDRESS, Place, Verdict};
use super::script;

/// Messages heard per second: the client asks for four samples, and the rest
/// comes once.
const MESSAGES: u32 = 40;

/// Lines of the page kept in the log per second, messages not understood
/// included. Apart from the messages: none of those is lost for a line.
const LINES: u32 = 10;

/// Links given to the browser per second: a page that would open them by
/// itself is not followed.
const LINKS: u32 = 1;

/// The page of one player.
pub(super) struct PageLink {
    events: PlayerEvents,
    /// Gives the page its video, taken by the first `loaded`.
    opening: Cell<Option<String>>,
    /// Our page was opened: nothing else takes its place.
    opened: Cell<bool>,
    messages: Budget,
    lines: Budget,
    links: Budget,
}

impl PageLink {
    pub(super) fn new(setup: &PlayerSetup, events: PlayerEvents) -> Self {
        Self {
            events,
            opening: Cell::new(Some(script::open(setup))),
            opened: Cell::new(false),
            messages: Budget::new(MESSAGES),
            lines: Budget::new(LINES),
            links: Budget::new(LINKS),
        }
    }

    /// The page says this. Returns the script to run in answer, if any.
    pub(super) fn heard(&self, now: Instant, text: &str) -> Option<String> {
        let line = match PageMessage::read(text) {
            Some(PageMessage::Loaded) => return self.opening.take(),
            Some(PageMessage::Player(event)) => {
                if self.messages.take(now) {
                    (self.events)(event);
                }
                return None;
            }
            Some(PageMessage::Log(line)) => line,
            None => "message not understood".to_owned(),
        };
        if self.lines.take(now) {
            tracing::debug!("page of the player: {line}");
        }
        None
    }

    /// The page is gone: its process ended, or it did not load. Before it said
    /// a word, the component did not start (F538).
    pub(super) fn lost(&self, why: &str) {
        tracing::warn!("page of the player: {why}");
        // Taken by the first word of the page.
        let opening = self.opening.take();
        let fault = match opening {
            Some(_) => PlayerFault::NotStarted,
            None => PlayerFault::Broken,
        };
        self.opening.set(opening);
        (self.events)(PlayerEvent::Failed(fault));
    }

    /// An address asked for in place of the page.
    pub(super) fn page(&self, now: Instant, address: &str, clicked: bool) -> Verdict {
        let first = !self.opened.get();
        let verdict = self.judged(now, Place::Page { first, clicked }, address);
        if verdict == Verdict::Load {
            self.opened.set(true);
        }
        verdict
    }

    /// An address asked for in a frame.
    pub(super) fn frame(&self, now: Instant, address: &str, clicked: bool) -> Verdict {
        self.judged(now, Place::Frame { clicked }, address)
    }

    /// An address asked for in a window of its own: there is never one.
    pub(super) fn window(&self, now: Instant, address: &str) -> Verdict {
        self.judged(now, Place::Window, address)
    }

    fn judged(&self, now: Instant, place: Place, address: &str) -> Verdict {
        let verdict = match address::judge(place, address) {
            Verdict::Browse if !self.links.take(now) => Verdict::Refuse,
            verdict => verdict,
        };
        if verdict == Verdict::Refuse && address != PAGE_ADDRESS {
            let site = address::site_of(address);
            tracing::debug!("page of the player: {site} refused, {place:?}");
        }
        verdict
    }
}

/// So many per second, no more.
struct Budget {
    most: u32,
    /// Start of the second under way, and what it took.
    taken: Cell<Option<(Instant, u32)>>,
}

impl Budget {
    fn new(most: u32) -> Self {
        Self {
            most,
            taken: Cell::new(None),
        }
    }

    fn take(&self, now: Instant) -> bool {
        let fresh = |since: Instant| now.saturating_duration_since(since) < Duration::from_secs(1);
        let (since, taken) = self
            .taken
            .get()
            .filter(|(since, _)| fresh(*since))
            .unwrap_or((now, 0));
        let left = taken < self.most;
        self.taken.set(Some((since, taken + u32::from(left))));
        left
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use disvoice_client_core::player::{PlayerMute, PlayerSound, PlayerVolume};
    use disvoice_protocol::VideoId;

    use super::*;

    type Heard = Rc<RefCell<Vec<PlayerEvent>>>;

    fn link() -> (PageLink, Heard) {
        let heard = Heard::default();
        let sink = Rc::clone(&heard);
        let setup = PlayerSetup {
            video: VideoId::new("dQw4w9WgXcQ").unwrap(),
            sound: PlayerSound {
                volume: PlayerVolume::from_level(0.25),
                mute: PlayerMute::Off,
            },
        };
        let events = Box::new(move |event| sink.borrow_mut().push(event));
        (PageLink::new(&setup, events), heard)
    }

    /// F537: a page that says anything, any number of times, gets its video
    /// once and is heard no more than so many times a second.
    #[test]
    fn a_hostile_page_is_bounded() {
        let (link, heard) = link();
        let now = Instant::now();
        let loaded = r#"{"k":"loaded"}"#;
        let opening = link.heard(now, loaded);
        assert_eq!(
            opening.as_deref(),
            Some("dv.open(\"dQw4w9WgXcQ\",25,false)")
        );
        assert_eq!(link.heard(now, loaded), None);
        let huge = format!(r#"{{"k":"log","m":"{}"}}"#, "a".repeat(100_000));
        for text in ["", "null", r#"{"k":"control"}"#, huge.as_str()] {
            assert_eq!(link.heard(now, text), None);
        }
        assert_eq!(*heard.borrow(), []);
        // However much it writes in the log, what counts is still heard.
        for _ in 0..1000 {
            link.heard(now, r#"{"k":"log","m":"again"}"#);
        }
        for _ in 0..1000 {
            link.heard(now, r#"{"k":"blocked"}"#);
        }
        assert_eq!(heard.borrow().len(), MESSAGES as usize);
        link.heard(now + Duration::from_secs(1), r#"{"k":"blocked"}"#);
        assert_eq!(heard.borrow().len(), MESSAGES as usize + 1);
    }

    #[test]
    fn a_page_that_ends_is_a_breakdown_here_alone() {
        let (link, heard) = link();
        link.heard(Instant::now(), r#"{"k":"loaded"}"#);
        link.lost("process ended");
        let broken = PlayerEvent::Failed(PlayerFault::Broken);
        assert_eq!(*heard.borrow(), [broken]);
    }

    /// F538: nothing heard from our own page, which comes from the program.
    #[test]
    fn a_component_that_ends_before_a_word_did_not_start() {
        let (link, heard) = link();
        link.lost("no web view");
        let not_started = PlayerEvent::Failed(PlayerFault::NotStarted);
        assert_eq!(*heard.borrow(), [not_started]);
    }

    #[test]
    fn the_page_opens_once_and_links_leave_one_at_a_time() {
        let (link, _) = link();
        let now = Instant::now();
        assert_eq!(link.page(now, PAGE_ADDRESS, false), Verdict::Load);
        assert_eq!(link.page(now, PAGE_ADDRESS, false), Verdict::Refuse);
        let embed = "https://www.youtube.com/embed/dQw4w9WgXcQ";
        assert_eq!(link.frame(now, embed, false), Verdict::Load);
        let watch = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        assert_eq!(link.window(now, watch), Verdict::Browse);
        assert_eq!(link.window(now, watch), Verdict::Refuse);
        assert_eq!(link.page(now, watch, true), Verdict::Refuse);
        let later = now + Duration::from_secs(1);
        assert_eq!(link.page(later, watch, true), Verdict::Browse);
    }
}
