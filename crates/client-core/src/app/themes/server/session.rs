//! What to ask the connected servers of their themes, and when (F509, F510),
//! as a pure state: a server says an identifier; the values are asked when no
//! copy has it, the image when the server is on screen. Nothing here reads the
//! disk or the network: the steps say what to do.
//!
//! One request and one image at a time for each server. What failed is asked
//! again only when its server comes back on screen, in its next session or for
//! its next theme, so that no server makes the client ask in a loop.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use disvoice_protocol::{ServerTheme, ThemeBackground, ThemeId};

use super::disk::DiskChange;
use super::{CopyImage, ServerCopies, ServerCopy};
use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;
use crate::app::interface_prefs::ServerThemes;
use crate::servers::{Jitter, ServerId};

/// Longest wait before the image of a theme that changes while its server is
/// on screen (F509): its members do not all ask for it at once.
const SPREAD: Duration = Duration::from_secs(10);

/// A connected server, as a pass reads it.
#[derive(Debug, Clone)]
pub(crate) struct Served {
    pub(crate) server: ServerId,
    pub(crate) address: ServerAddress,
    /// Its theme, as it says it.
    pub(crate) announced: Option<ThemeId>,
    /// Is its file session open?
    pub(crate) open: bool,
    /// Is it on screen?
    pub(crate) shown: bool,
}

/// An image to fetch: `GET /themes/<id>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageOrder {
    pub(crate) server: ServerId,
    pub(crate) theme: ThemeId,
    pub(crate) announced: ThemeBackground,
}

/// What to do after a change.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// `fetch_server_theme`, whose answer carries this ticket.
    Ask(ServerId, u64),
    /// Fetch this image.
    Fetch(ImageOrder),
    /// Stop that fetch.
    Cancel(ServerId, ThemeId),
    /// Write or erase a copy.
    Disk(DiskChange),
}

/// The answer to `fetch_server_theme`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Reply {
    /// The theme the server has now, or none.
    Theme(Option<ServerTheme>),
    /// Refused, or lost with the session.
    Failed,
}

/// The outcome of the fetch of an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fetched {
    /// The announced image, checked.
    Whole(BackdropPicture),
    /// Not the announced one: never asked again.
    Refused,
    /// Missing on the server, or a failure of the network: asked again when the
    /// server comes back on screen, or in the next session.
    Failed,
}

/// A request on its way.
#[derive(Debug, Clone, Copy)]
struct Asked {
    ticket: u64,
    /// Theme announced when it was sent.
    announced: ThemeId,
}

/// The image of a session.
#[derive(Debug, Clone, Copy, Default)]
enum Image {
    /// Nothing asked.
    #[default]
    Idle,
    /// To be asked at this moment (F509).
    Waiting(ThemeId, Instant),
    /// On its way.
    Asked(ThemeId),
    /// Not received, and not asked again while the server stays on screen.
    Failed(ThemeId),
}

/// The last answer to `fetch_server_theme`.
#[derive(Debug, Clone, Copy, Default)]
enum Answered {
    /// None yet.
    #[default]
    Never,
    /// Nothing came for this announced theme.
    Failed(ThemeId),
    /// The theme announced when it came, and the one it gave, if it could be
    /// applied. The two differ when the answer is ahead of the announcement.
    Given(ThemeId, Option<ThemeId>),
}

/// What is known of a server since it is connected.
#[derive(Debug, Clone, Default)]
struct Session {
    announced: Option<ThemeId>,
    answered: Answered,
    asked: Option<Asked>,
    image: Image,
    shown: bool,
    /// The theme changed while the server was on screen: its image waits.
    live: bool,
}

impl Session {
    /// The first pass of a session: the theme it finds is not a change.
    fn begun(at: &Served) -> Self {
        Self {
            announced: at.announced,
            shown: at.shown,
            ..Self::default()
        }
    }

    /// The server on this pass. A theme that differs from the one it had is a
    /// change seen live, if the server was and is still on screen. What failed
    /// is tried again when it comes back there.
    fn read(&mut self, at: &Served) {
        if at.shown && !self.shown {
            if let Answered::Failed(_) = self.answered {
                self.answered = Answered::Never;
            }
            if let Image::Failed(_) = self.image {
                self.image = Image::Idle;
            }
        }
        let changed = self.announced != at.announced;
        self.live = at.shown && (self.live || changed && self.shown);
        self.announced = at.announced;
        self.shown = at.shown;
    }

    /// Is `copy` the theme the server has, as far as is known?
    fn is_current(&self, copy: &ServerCopy) -> bool {
        self.announced.is_some_and(|announced| {
            copy.id() == announced
                || matches!(self.answered, Answered::Given(asked, Some(given))
                    if asked == announced && given == copy.id())
        })
    }

    /// Theme to ask for: it is not at hand, and no answer came for it.
    fn missing(&self, copy: Option<&ServerCopy>) -> Option<ThemeId> {
        let announced = self.announced?;
        let at_hand = copy.is_some_and(|copy| self.is_current(copy));
        let answered = match self.answered {
            Answered::Never => false,
            Answered::Failed(asked) | Answered::Given(asked, _) => asked == announced,
        };
        (!at_hand && !answered && self.asked.is_none()).then_some(announced)
    }

    /// Gives up the image waited for or on its way; the theme whose fetch is
    /// to be stopped, if any.
    fn give_up_image(&mut self) -> Option<ThemeId> {
        let on_its_way = match self.image {
            Image::Idle | Image::Failed(_) => return None,
            Image::Waiting(..) => None,
            Image::Asked(theme) => Some(theme),
        };
        self.image = Image::Idle;
        on_its_way
    }

    /// The image `wanted` now: `true` when it is time to ask for it.
    fn due(&mut self, wanted: ThemeId, now: Instant, spread: &dyn Jitter) -> bool {
        let due = match self.image {
            Image::Asked(_) => return false,
            Image::Failed(theme) if theme == wanted => return false,
            Image::Waiting(theme, until) if theme == wanted => until,
            Image::Idle | Image::Failed(_) | Image::Waiting(..) if self.live => {
                now + SPREAD.mul_f64(spread.sample())
            }
            Image::Idle | Image::Failed(_) | Image::Waiting(..) => now,
        };
        if due > now {
            self.image = Image::Waiting(wanted, due);
            return false;
        }
        self.live = false;
        self.image = Image::Asked(wanted);
        true
    }

    /// Theme of the image waited for or on its way.
    fn image_of(&self) -> Option<ThemeId> {
        match self.image {
            Image::Waiting(theme, _) | Image::Asked(theme) => Some(theme),
            Image::Idle | Image::Failed(_) => None,
        }
    }
}

/// The sessions of the connected servers.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sessions {
    by_server: HashMap<ServerId, Session>,
    /// Number of the last request, whatever its server: an answer to another
    /// than the awaited one is dropped.
    tickets: u64,
}

impl Sessions {
    /// Follows what the connected servers say. A server no longer connected is
    /// forgotten with what it was asked; `themes` ignored, nothing is asked and
    /// what was on its way is given up (F510).
    pub(crate) fn settle(
        &mut self,
        copies: &mut ServerCopies,
        served: &[Served],
        themes: ServerThemes,
        (now, spread): (Instant, &dyn Jitter),
    ) -> Vec<Step> {
        let mut steps = Vec::new();
        self.by_server.retain(|server, session| {
            let connected = served.iter().any(|at| at.server == *server);
            if !connected && let Some(theme) = session.give_up_image() {
                steps.push(Step::Cancel(*server, theme));
            }
            connected
        });
        for at in served {
            let session = self.by_server.entry(at.server);
            let session = session.or_insert_with(|| Session::begun(at));
            session.read(at);
            if at.announced.is_none() && copies.remove(&at.address) {
                steps.push(Step::Disk(DiskChange::Forget(at.address.clone())));
            }
            let copy = match themes {
                ServerThemes::Followed => copies.get(&at.address),
                ServerThemes::Ignored => {
                    session.asked = None;
                    session.answered = Answered::Never;
                    session.live = false;
                    None
                }
            };
            if themes == ServerThemes::Followed
                && let Some(announced) = session.missing(copy)
            {
                self.tickets += 1;
                let ticket = self.tickets;
                session.asked = Some(Asked { ticket, announced });
                steps.push(Step::Ask(at.server, ticket));
            }
            steps.extend(follow_image(session, at, copy, (now, spread)));
        }
        steps
    }

    /// The answer to the request `ticket`. One that is not awaited any more is
    /// dropped, as is one older than the last announcement: the theme is then
    /// asked again. An answer may be ahead of its announcement.
    pub(crate) fn answered(
        &mut self,
        copies: &mut ServerCopies,
        (server, address): (ServerId, &ServerAddress),
        (ticket, reply): (u64, Reply),
    ) -> Option<Step> {
        let session = self.by_server.get_mut(&server)?;
        let asked = session.asked.take_if(|asked| asked.ticket == ticket)?;
        let announced = session.announced?;
        let theme = match reply {
            Reply::Theme(theme) => theme,
            Reply::Failed => {
                // The former theme stays, if there is one.
                session.answered = Answered::Failed(asked.announced);
                return None;
            }
        };
        let given = theme.as_ref().map(|theme| theme.id);
        if asked.announced != announced && given != Some(announced) {
            return None;
        }
        session.live |= session.shown && given != Some(asked.announced);
        let copy = theme.and_then(|theme| {
            ServerCopy::checked(theme)
                .inspect_err(|error| tracing::warn!("theme of a server ignored: {error}"))
                .ok()
        });
        session.answered = Answered::Given(announced, copy.as_ref().map(ServerCopy::id));
        match copy {
            Some(copy) if copies.get(address).map(ServerCopy::id) == Some(copy.id()) => None,
            Some(copy) => {
                copies.put(address.clone(), copy.clone());
                Some(Step::Disk(DiskChange::Save(address.clone(), copy, None)))
            }
            None => {
                let had = copies.remove(address);
                had.then(|| Step::Disk(DiskChange::Forget(address.clone())))
            }
        }
    }

    /// The outcome of the fetch of the image of `theme`; one that is not
    /// awaited any more is dropped.
    pub(crate) fn fetched(
        &mut self,
        copies: &mut ServerCopies,
        (server, address): (ServerId, &ServerAddress),
        (theme, outcome): (ThemeId, Fetched),
    ) -> Option<Step> {
        let session = self.by_server.get_mut(&server)?;
        if !matches!(session.image, Image::Asked(awaited) if awaited == theme) {
            return None;
        }
        session.image = Image::Idle;
        let copy = copies.copy_mut(address, theme)?;
        let CopyImage::Missing(announced) = copy.image else {
            return None;
        };
        let picture = match outcome {
            Fetched::Whole(picture) => {
                copy.image = CopyImage::Kept(announced);
                Some(picture)
            }
            Fetched::Refused => {
                copy.image = CopyImage::Refused;
                None
            }
            Fetched::Failed => {
                session.image = Image::Failed(theme);
                return None;
            }
        };
        let copy = copy.clone();
        if let Some(picture) = picture.clone() {
            copies.hold(address.clone(), theme, picture);
        }
        let saved = DiskChange::Save(address.clone(), copy, picture);
        Some(Step::Disk(saved))
    }

    /// Time until the first image waited for is to be asked, if there is one.
    pub(crate) fn due_in(&self, now: Instant) -> Option<Duration> {
        let waits = self.by_server.values().filter_map(|session| {
            if let Image::Waiting(_, until) = session.image {
                Some(until.saturating_duration_since(now))
            } else {
                None
            }
        });
        waits.min()
    }
}

/// The image of `copy`, asked while its server is on screen and gives files.
/// Any other one waited for or on its way is given up.
fn follow_image(
    session: &mut Session,
    at: &Served,
    copy: Option<&ServerCopy>,
    (now, spread): (Instant, &dyn Jitter),
) -> Vec<Step> {
    let copy = copy.filter(|copy| at.shown && at.open && session.is_current(copy));
    let wanted = copy.and_then(|copy| match copy.image {
        CopyImage::Missing(announced) => Some((copy.id(), announced)),
        CopyImage::None | CopyImage::Refused | CopyImage::Kept(_) => None,
    });
    let mut steps = Vec::new();
    if session.image_of() != wanted.map(|(theme, _)| theme)
        && let Some(theme) = session.give_up_image()
    {
        steps.push(Step::Cancel(at.server, theme));
    }
    if let Some((theme, announced)) = wanted
        && session.due(theme, now, spread)
    {
        steps.push(Step::Fetch(ImageOrder {
            server: at.server,
            theme,
            announced,
        }));
    }
    steps
}
