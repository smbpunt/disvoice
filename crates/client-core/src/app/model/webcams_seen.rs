//! Webcams of the voice channel one is in (F478): the others' are watched at
//! once, without a click, unless they are hidden, one by one or all together.
//! These choices last until the channel is left. A webcam that cannot be shown
//! is not asked for again by itself: why is said in its place.

use std::collections::BTreeMap;

use disvoice_protocol::{ErrorCode, UserId, VideoKind};

use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::Place;
use crate::i18n::{ConnectionText, Lang, ShareLabel, Translated, WebcamLabel};
use crate::media::VideoId;
use crate::servers::RequestError;

/// Is a webcam to be shown?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Sight {
    #[default]
    Shown,
    Hidden,
}

/// Why a webcam cannot be shown.
#[derive(Debug, Clone)]
pub(super) enum Failure {
    /// The video link was lost for good: nothing to do with this webcam.
    Link,
    /// It cannot be decoded, or the server refuses it.
    Webcam(Translated),
}

/// What I chose to see of the webcams of a channel, and those that failed.
#[derive(Debug, Clone, Default)]
pub(crate) struct WebcamsSeen {
    /// Voice channel these choices are about.
    place: Option<Place>,
    /// The others' webcams, those turned on later included.
    others: Sight,
    /// Those chosen one by one, mine included.
    chosen: BTreeMap<UserId, Sight>,
    /// Why these cannot be shown.
    failed: BTreeMap<UserId, Failure>,
}

impl WebcamsSeen {
    /// Is the webcam of `user` hidden, `me` being the one who looks?
    pub(crate) fn hidden(&self, user: UserId, me: UserId) -> bool {
        // "Hide the webcams" is about the others: mine has its own button.
        let unsaid = if user == me {
            Sight::Shown
        } else {
            self.others
        };
        let sight = self.chosen.get(&user).copied().unwrap_or(unsaid);
        sight == Sight::Hidden
    }

    /// Why it cannot be shown, if it cannot.
    pub(crate) fn failure(&self, user: UserId) -> Option<Translated> {
        self.failed.get(&user).map(|failure| match failure {
            Failure::Link => ShareLabel::VideoLinkFailed.translated(),
            Failure::Webcam(why) => why.clone(),
        })
    }

    /// It cannot be shown: no longer asked for, until I try again or it is
    /// turned on again.
    pub(super) fn failed(&mut self, user: UserId, why: Failure) {
        self.failed.insert(user, why);
    }

    /// The video link is another one: what failed on the last one is tried
    /// again.
    pub(super) fn forget_failures(&mut self) {
        self.failed.clear();
    }

    /// The video link is back: what it alone kept from showing is asked for
    /// again.
    pub(super) fn link_is_back(&mut self) {
        let other = |failure: &Failure| !matches!(failure, Failure::Link);
        self.failed.retain(|_, failure| other(failure));
    }

    fn choose(&mut self, user: UserId, sight: Sight) {
        self.chosen.insert(user, sight);
        self.failed.remove(&user);
    }

    fn choose_others(&mut self, sight: Sight, me: Option<UserId>) {
        self.others = sight;
        self.chosen.retain(|user, _| Some(*user) == me);
        self.failed.clear();
    }
}

/// Why the server does not send a webcam, in plain words.
pub(super) fn view_refusal(error: &RequestError, zone: TimeZoneChoice) -> Translated {
    match error {
        RequestError::Rejected(ErrorCode::NotFound | ErrorCode::InvalidState) => {
            WebcamLabel::ViewRefused.translated()
        }
        other => {
            Translated::new(|lang: Lang| ConnectionText::Request(other.clone(), zone).text(lang))
        }
    }
}

impl AppModel {
    /// The choices of the channel one is in: those of the last one are
    /// forgotten.
    fn webcams_here(&mut self, states: &dyn ServerStates) -> &mut WebcamsSeen {
        let place = states.active_voice();
        let seen = &mut self.share.webcams;
        if seen.place != place {
            *seen = WebcamsSeen {
                place,
                ..WebcamsSeen::default()
            };
        }
        seen
    }

    /// This webcam is shown again, or tried again.
    pub(super) fn show_webcam(&mut self, user: UserId, states: &dyn ServerStates) {
        self.webcams_here(states).choose(user, Sight::Shown);
    }

    /// This webcam is hidden: it is no longer received (F478).
    pub(super) fn hide_webcam(&mut self, user: UserId, states: &dyn ServerStates) {
        self.webcams_here(states).choose(user, Sight::Hidden);
    }

    /// "Hide the webcams" or "Show the webcams": those of the others, whatever
    /// was chosen for each.
    pub(super) fn show_webcams(&mut self, sight: Sight, states: &dyn ServerStates) {
        let me = self.my_id_in_voice(states);
        if sight == Sight::Shown {
            self.share.retries = 0;
        }
        self.webcams_here(states).choose_others(sight, me);
    }

    fn my_id_in_voice(&self, states: &dyn ServerStates) -> Option<UserId> {
        let (server, _) = states.active_voice()?;
        Some(states.state(server)?.user_id())
    }

    /// Watches the webcams of the others in the channel, except those that are
    /// hidden or cannot be shown.
    pub(super) fn follow_webcams(&mut self, states: &dyn ServerStates) {
        self.webcams_here(states);
        let Some(place) = self.voice_place(states) else {
            return;
        };
        let Some(state) = states.state(place.0) else {
            return;
        };
        let me = state.user_id();
        let here = state.webcams().iter();
        let here = here.filter(|webcam| webcam.channel_id == place.1 && webcam.user_id != me);
        let here: Vec<_> = here.map(|webcam| webcam.user_id).collect();
        let seen = &mut self.share.webcams;
        seen.failed.retain(|user, _| here.contains(user));
        let watched = &mut self.share.watched;
        watched.retain(|watched| {
            watched.video.kind != VideoKind::Webcam || !seen.hidden(watched.video.user, me)
        });
        if !self.share.can_watch {
            return;
        }
        let shown = |user: &UserId| !seen.hidden(*user, me) && seen.failure(*user).is_none();
        for user in here.into_iter().filter(shown) {
            self.share.place = Some(place);
            watched.add(VideoId::webcam(user), self.prefs.audio.share_volume);
        }
    }

    /// The webcams watched cannot be shown any more, for this reason.
    pub(super) fn webcams_failed(&mut self, webcams: &[VideoId], why: &Failure) {
        for video in webcams {
            if video.kind == VideoKind::Webcam {
                self.share.webcams.failed(video.user, why.clone());
            }
        }
    }

    /// Why the webcam of `user` is not shown although it is not hidden; the
    /// system may have no decoder at all.
    pub(crate) fn webcam_failure(&self, user: UserId) -> Option<Translated> {
        if !self.share.can_watch {
            return Some(ShareLabel::NoDecoder.translated());
        }
        self.share.webcams.failure(user)
    }
}
