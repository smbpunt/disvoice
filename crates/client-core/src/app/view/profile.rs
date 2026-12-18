//! "Profile" tab of the settings, as shown (F304): the connected servers
//! to choose from, my profile on the chosen one (only the parts it
//! enables, F305), my status, the automatic absence (F288, F292) and the
//! identity (F63). Fixed labels are read by the interface from
//! [`crate::i18n::ProfileLabel`].

use std::sync::Arc;

use disvoice_protocol::LinkSite;

use super::super::intent::Field;
use super::super::model::{AppModel, STATUSES};
use super::super::monogram::Monogram;
use super::super::panels::profile::{
    MyProfile, PartState, PhotoStage, ProfileField, ProfilePage, ProfilePart, Reading,
};
use super::super::states::ServerStates;
use super::panel_types::{IdentityView, SettingsView};
use super::panels::identity_view;
use super::presence::StatusChoiceView;
use super::{FieldView, field_view};
use crate::i18n::{Lang, PresenceLabel, ProfileLabel, ProfileText};
use crate::presence::{AutoAway, AwayDelay};
use crate::profile::{LinkRefusal, PhotoRefusal, SITES, link_address};
use crate::servers::ServerId;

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
    /// My profile read, or not yet.
    pub reading: ReadingView,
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

/// The picture part (F297, F298, F302).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoView {
    /// The chosen picture.
    pub stage: PhotoStageView,
    /// The server holds a picture of mine: it can be removed.
    pub has_photo: bool,
    /// Sending or removing.
    pub state: PartView,
    /// "Save" greyed: another picture is being sent, and this says so.
    pub blocked: Option<String>,
}

/// The chosen picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhotoStageView {
    /// Nothing chosen.
    Idle,
    /// Being prepared.
    Preparing,
    /// Refused by the client, and why (F297).
    Refused(String),
    /// Prepared: its bytes, square, under the key `key`.
    Preview {
        /// Key of the preview, new for each chosen picture.
        key: u64,
        /// Encoded bytes.
        bytes: Arc<[u8]>,
    },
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
        .map(|(server, mine)| mine_view(model, *server, mine, lang));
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

fn mine_view(model: &AppModel, server: ServerId, mine: &MyProfile, lang: Lang) -> MyProfileView {
    let reading = match &mine.reading {
        Reading::Pending => ReadingView::Loading,
        Reading::Failed(why) => ReadingView::Failed(why.text(lang).to_owned()),
        Reading::Read(_) => ReadingView::Read(Box::new(parts_view(model, server, mine, lang))),
    };
    MyProfileView {
        server,
        monogram: Monogram::of(mine.nickname.text()),
        reading,
    }
}

fn parts_view(model: &AppModel, server: ServerId, mine: &MyProfile, lang: Lang) -> MyPartsView {
    let shows = |part| mine.shows(part);
    let sending = model.profile.sending_to(server);
    MyPartsView {
        nickname: field_view(&mine.nickname),
        nickname_state: part(&mine.parts.nickname, lang),
        photo: shows(ProfilePart::Photo).then(|| PhotoView {
            stage: photo_stage(&mine.photo, lang),
            has_photo: mine.has_photo(),
            state: if sending {
                PartView::Saving
            } else {
                part(&mine.parts.photo, lang)
            },
            blocked: (model.profile.sending() && !sending)
                .then(|| ProfileLabel::PhotoBusy.text(lang).to_owned()),
        }),
        tagline: shows(ProfilePart::Tagline).then(|| TaglineView {
            field: field_view(&mine.tagline),
            state: part(&mine.parts.tagline, lang),
        }),
        links: shows(ProfilePart::Links).then(|| links(mine, lang)),
    }
}

fn links(mine: &MyProfile, lang: Lang) -> LinksView {
    let links = mine
        .links
        .iter()
        .map(|link| LinkView {
            site: ProfileLabel::Site(link.site).text(lang).to_owned(),
            handle: link.handle.as_str().to_owned(),
            address: link_address(link),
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
        state: part(&mine.parts.links, lang),
    }
}

fn photo_stage(stage: &PhotoStage, lang: Lang) -> PhotoStageView {
    match stage {
        PhotoStage::Idle => PhotoStageView::Idle,
        PhotoStage::Preparing(_) => PhotoStageView::Preparing,
        PhotoStage::Refused(refusal) => {
            let label = match refusal {
                PhotoRefusal::Gif => ProfileLabel::GifRefused,
                PhotoRefusal::TooHeavy => ProfileLabel::TooHeavy,
                PhotoRefusal::NotAnImage => ProfileLabel::NotAnImage,
                PhotoRefusal::TooManyPixels => ProfileLabel::TooManyPixels,
                PhotoRefusal::Encoding => ProfileLabel::NotPrepared,
            };
            PhotoStageView::Refused(label.text(lang).to_owned())
        }
        PhotoStage::Preview(key, photo) => PhotoStageView::Preview {
            key: *key,
            bytes: Arc::clone(&photo.bytes),
        },
    }
}

fn part(state: &PartState, lang: Lang) -> PartView {
    match state {
        PartState::Idle => PartView::Idle,
        PartState::Saving => PartView::Saving,
        PartState::Saved => PartView::Saved,
        PartState::Failed(why) => PartView::Failed(why.text(lang).to_owned()),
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
