//! "Profile" tab of the settings, as shown (F304): the connected servers
//! to choose from, my profile on the chosen one (only the parts it
//! enables, F305), my refusal of direct messages and my blocked members
//! (F335, F339), my status, the automatic absence (F288, F292) and the
//! identity (F63). Fixed labels are read by the interface from
//! [`crate::i18n::ProfileLabel`].

use disvoice_protocol::LinkSite;

use super::super::arming::ArmTarget;
use super::super::intent::Field;
use super::super::model::{AppModel, STATUSES};
use super::super::monogram::Monogram;
use super::super::panels::profile::{
    MyProfile, PartState, ProfileField, ProfilePage, ProfilePart, Reading, SAVED_SHOWN,
};
use super::super::states::ServerStates;
use super::panel_types::{IdentityView, SettingsView};
use super::panels::identity_view;
use super::presence::StatusChoiceView;
use super::{ConfirmView, FieldView, field_view};
use crate::i18n::{GestureLabel, Lang, PresenceLabel, ProfileLabel, ProfileText};
use crate::presence::{AutoAway, AwayDelay};
use crate::profile::{LinkRefusal, SITES, link_address};
use crate::servers::ServerId;

mod direct;
mod photo;

pub use direct::{BlockedRowView, BlockedView, DirectPartView, RefuseView};
pub use photo::{PhotoStageView, PhotoView};

/// The "Profile" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileView {
    /// Connected servers, in the order of the list (F304); empty: none.
    pub servers: Vec<ServerChoiceView>,
    /// My profile on the chosen server; `None`: no server connected.
    pub mine: Option<MyProfileView>,
    /// My status, chosen by hand for all my servers (F284).
    pub statuses: Vec<StatusChoiceView>,
    /// "Go away automatically" and its delay (F288).
    pub auto_away: AutoAwayView,
    /// Identity export and import (F63), unchanged.
    pub identity: IdentityView,
}

/// A connected server of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerChoiceView {
    /// Server.
    pub server: ServerId,
    /// Its name.
    pub name: String,
    /// It is the one shown.
    pub chosen: bool,
}

/// My profile on the chosen server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyProfileView {
    /// Server.
    pub server: ServerId,
    /// My initials and tint, in place of a picture.
    pub monogram: Monogram,
    /// The picture my avatar shows: the preview of the one chosen, or mine
    /// on that server once in memory (F298, F300).
    pub photo: Option<crate::app::PhotoKey>,
    /// My profile read, or not yet.
    pub reading: ReadingView,
    /// My refusal of direct messages and my blocked members (F335,
    /// F339).
    pub direct: Option<DirectPartView>,
}

impl MyProfileView {
    /// The parts that can be changed, once my profile is read.
    pub fn parts(&self) -> Option<&MyPartsView> {
        match &self.reading {
            ReadingView::Read(parts) => Some(parts),
            ReadingView::Loading | ReadingView::Failed(_) => None,
        }
    }
}

/// My profile read, or not yet: until it is, nothing of it can be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadingView {
    /// Being read.
    Loading,
    /// Not read, and why; "Retry" reads it again.
    Failed(String),
    /// Read: the parts to change.
    Read(Box<MyPartsView>),
}

/// The parts of my profile, once read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyPartsView {
    /// My nickname (F278).
    pub nickname: FieldView,
    /// Saving of the nickname.
    pub nickname_state: PartView,
    /// My picture; `None`: pictures disabled on this server (F305).
    pub photo: Option<PhotoView>,
    /// My tagline; `None`: taglines disabled.
    pub tagline: Option<TaglineView>,
    /// My links; `None`: links disabled.
    pub links: Option<LinksView>,
}

/// Where a saved part stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartView {
    /// Nothing to say.
    Idle,
    /// Being saved.
    Saving,
    /// Saved.
    Saved,
    /// Refused, and why.
    Failed(String),
}

/// The tagline part (F293).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaglineView {
    /// The typed tagline.
    pub field: FieldView,
    /// Its saving.
    pub state: PartView,
}

/// The links part (F294).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinksView {
    /// The links of the list.
    pub links: Vec<LinkView>,
    /// The sites to choose from for a new link.
    pub sites: Vec<SiteChoiceView>,
    /// Address or account name being typed.
    pub field: FieldView,
    /// The typed link was refused, and why.
    pub error: Option<String>,
    /// A link can still be added (5 at most).
    pub can_add: bool,
    /// Saving of the list.
    pub state: PartView,
}

/// A link of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkView {
    /// Name of the site.
    pub site: String,
    /// Account name.
    pub handle: String,
    /// Address rebuilt from the site and the account name (F295).
    pub address: String,
    /// Its trash (F569).
    pub remove: ConfirmView,
}

/// A site of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteChoiceView {
    /// Site.
    pub site: LinkSite,
    /// Its name.
    pub name: String,
    /// It is the one chosen.
    pub chosen: bool,
}

/// "Go away automatically" (F288, F292).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoAwayView {
    /// The box is checked.
    pub on: bool,
    /// The system measures inactivity; otherwise the setting is greyed
    /// out with "Unavailable on this system." (F292).
    pub available: bool,
    /// The delays offered.
    pub delays: Vec<DelayChoiceView>,
}

/// A delay of the automatic absence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelayChoiceView {
    /// Delay.
    pub delay: AwayDelay,
    /// "15 minutes".
    pub label: String,
    /// It is the one chosen.
    pub chosen: bool,
}

impl SettingsView {
    /// Field of the displayed tab, if it shows it.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        let profile = match self {
            SettingsView::Profile(profile) => profile,
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Notifications(_)
            | SettingsView::Appearance(_)
            | SettingsView::About(_) => return None,
        };
        let mine = profile.mine.as_ref().and_then(MyProfileView::parts);
        match ProfileField::of(field)? {
            ProfileField::IdentityPath => Some(&profile.identity.path),
            ProfileField::Nickname => mine.map(|mine| &mine.nickname),
            ProfileField::Tagline => mine?.tagline.as_ref().map(|tagline| &tagline.field),
            ProfileField::Link => mine?.links.as_ref().map(|links| &links.field),
        }
    }
}

/// The tab as shown.
pub(super) fn view(model: &AppModel, page: &ProfilePage, states: &dyn ServerStates) -> ProfileView {
    let lang = model.lang();
    let shown = page.server();
    let servers = model
        .connected(states)
        .into_iter()
        .filter_map(|server| {
            let name = states.state(server)?.name().to_string();
            let chosen = shown == Some(server);
            Some(ServerChoiceView {
                server,
                name,
                chosen,
            })
        })
        .collect::<Vec<_>>();
    let mine = page
        .mine
        .as_ref()
        .filter(|(server, _)| servers.iter().any(|choice| choice.server == *server))
        .map(|(server, mine)| mine_view(model, *server, mine, states));
    ProfileView {
        servers,
        mine,
        statuses: STATUSES
            .into_iter()
            .map(|status| StatusChoiceView {
                status,
                label: PresenceLabel::Status(status).text(lang).to_owned(),
                chosen: status == model.presence.chosen,
            })
            .collect(),
        auto_away: auto_away(model, lang),
        identity: identity_view(model, &page.identity),
    }
}

fn mine_view(
    model: &AppModel,
    server: ServerId,
    mine: &MyProfile,
    states: &dyn ServerStates,
) -> MyProfileView {
    let lang = model.lang();
    let photo = model.my_photo_key(states.state(server), server, &mine.photo);
    let reading = match &mine.reading {
        Reading::Pending => ReadingView::Loading,
        Reading::Failed(why) => ReadingView::Failed(why.text(lang).to_owned()),
        Reading::Read(_) => {
            ReadingView::Read(Box::new(parts_view(model, states, (server, mine), lang)))
        }
    };
    let online = model
        .slot(server)
        .is_some_and(super::super::model::Slot::is_online);
    MyProfileView {
        server,
        monogram: Monogram::of(mine.nickname.text()),
        photo,
        reading,
        direct: states
            .state(server)
            .map(|state| direct::view(model, (server, state), &mine.direct, online)),
    }
}

fn parts_view(
    model: &AppModel,
    states: &dyn ServerStates,
    (server, mine): (ServerId, &MyProfile),
    lang: Lang,
) -> MyPartsView {
    let shows = |part| mine.shows(part);
    MyPartsView {
        nickname: field_view(&mine.nickname),
        nickname_state: part(model, &mine.parts.nickname),
        photo: shows(ProfilePart::Photo).then(|| photo::view(model, states, (server, mine), lang)),
        tagline: shows(ProfilePart::Tagline).then(|| TaglineView {
            field: field_view(&mine.tagline),
            state: part(model, &mine.parts.tagline),
        }),
        links: shows(ProfilePart::Links).then(|| links(model, server, mine, lang)),
    }
}

fn links(model: &AppModel, server: ServerId, mine: &MyProfile, lang: Lang) -> LinksView {
    let remove = ProfileLabel::RemoveLink.text(lang);
    let question = GestureLabel::DeleteQuestion.text(lang);
    let links = mine
        .links
        .iter()
        .map(|link| LinkView {
            site: ProfileLabel::Site(link.site).text(lang).to_owned(),
            handle: link.handle.as_str().to_owned(),
            address: link_address(link),
            remove: model.confirm_view(
                ArmTarget::ProfileLink(server, link.clone()),
                (remove, question, remove),
            ),
        })
        .collect::<Vec<_>>();
    let error = mine.link_error.map(|refusal| match refusal {
        LinkRefusal::OtherSite => ProfileLabel::OtherSite.text(lang).to_owned(),
        LinkRefusal::InvalidHandle(site) => ProfileText::InvalidHandle(site).text(lang),
        LinkRefusal::TooMany => ProfileLabel::TooManyLinks.text(lang).to_owned(),
        LinkRefusal::Duplicate => ProfileLabel::DuplicateLink.text(lang).to_owned(),
    });
    LinksView {
        can_add: links.len() < disvoice_protocol::MAX_PROFILE_LINKS,
        links,
        sites: SITES
            .into_iter()
            .map(|site| SiteChoiceView {
                site,
                name: ProfileLabel::Site(site).text(lang).to_owned(),
                chosen: site == mine.site,
            })
            .collect(),
        field: field_view(&mine.handle),
        error,
        state: part(model, &mine.parts.links),
    }
}

/// How a part stands: « Enregistré ✓ » for two seconds after its `ack`
/// (F376), on the model's clock.
fn part(model: &AppModel, state: &PartState) -> PartView {
    match state {
        PartState::Idle => PartView::Idle,
        PartState::Saving => PartView::Saving,
        PartState::Saved(at) if model.storage.clock.now() < *at + SAVED_SHOWN => PartView::Saved,
        PartState::Saved(_) => PartView::Idle,
        PartState::Failed(why) => PartView::Failed(why.text(model.lang()).to_owned()),
    }
}

fn auto_away(model: &AppModel, lang: Lang) -> AutoAwayView {
    let chosen = model.interface.away_delay;
    AutoAwayView {
        on: model.interface.auto_away == AutoAway::On,
        available: model.presence.supported,
        delays: AwayDelay::ALL
            .into_iter()
            .map(|delay| DelayChoiceView {
                delay,
                label: ProfileText::Minutes(delay.minutes()).text(lang),
                chosen: delay == chosen,
            })
            .collect(),
    }
}
