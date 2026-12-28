//! "Notifications" tab (F349) and the "Notifications" menu of a server or
//! a place (F342): what they show, from the model.

use disvoice_protocol::{ChannelId, ChannelKind, FeatureState, PlaybackMedia};

use super::super::intent::{Intent, LevelTarget, NotifyIntent, PlaybackOrder, SettingsTab};
use super::super::model::AppModel;
use super::super::model::notifications::place_kind;
use super::super::model::playback::sees_queue;
use super::{CheckboxView, SettingToggleView};
use crate::desktop::Authorization;
use crate::i18n::{Lang, NotifyLabel, PlaybackLabel};
use crate::notify::{Level, Preview, ReplyNotice, Switch};
use crate::servers::ServerId;
use crate::state::ServerState;

/// A level among the three (F342).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelOption {
    /// « Tout », « Mentions seulement », « Rien ».
    pub label: String,
    /// The level that applies now, set or inherited.
    pub selected: bool,
    /// Action of a click.
    pub intent: Intent,
}

/// "Notifications" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationsView {
    /// Tab title.
    pub title: String,
    /// « Notifications système », greyed where the system offers none
    /// (F129); its note is what the system says of its authorization
    /// (F348), nothing until it said.
    pub system: SettingToggleView,
    /// « Ouvrir les réglages du système », under a refusal (F348).
    pub open_settings: Option<(String, Intent)>,
    /// « Niveau par défaut ».
    pub default_level_title: String,
    /// Its three choices.
    pub default_levels: Vec<LevelOption>,
    /// « Me notifier pour @tous ».
    pub everyone: CheckboxView,
    /// « Me prévenir quand on répond à mes messages » (F216).
    pub replies: CheckboxView,
    /// « Masquer l'aperçu ».
    pub hide_preview: CheckboxView,
    /// « Couper les sons de messages quand le système est en « Ne pas
    /// déranger » », greyed with « Indisponible sur ce système. » where
    /// the client cannot read that mode (F344).
    pub quiet_sounds: SettingToggleView,
}

/// "Notifications" menu of the displayed server or one of its places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelMenuView {
    /// « Notifications ».
    pub title: String,
    /// What it sets: the server, or the place right clicked.
    pub target: LevelTarget,
    /// The three levels.
    pub options: Vec<LevelOption>,
    /// The queues of a voice channel that have an item, music then videos, for
    /// whoever sees them (F528).
    pub queues: Vec<(String, Intent)>,
}

pub(super) fn view(model: &AppModel) -> NotificationsView {
    let lang = model.lang();
    let prefs = &model.notifications.prefs;
    let checkbox = |label: NotifyLabel, on: bool, action: NotifyIntent| CheckboxView {
        label: label.text(lang).to_owned(),
        on,
        intent: Intent::Notify(action),
    };
    let authorization = model.notifications.authorization;
    NotificationsView {
        title: SettingsTab::Notifications.text(lang).to_owned(),
        system: SettingToggleView {
            label: NotifyLabel::System.text(lang).to_owned(),
            on: prefs.system == Switch::On,
            enabled: authorization != Authorization::Unavailable,
            note: authorization_line(authorization).map(|label| label.text(lang).to_owned()),
            intent: Intent::Notify(NotifyIntent::ToggleSystem),
        },
        open_settings: (authorization == Authorization::Denied).then(|| {
            (
                NotifyLabel::OpenSettings.text(lang).to_owned(),
                Intent::Notify(NotifyIntent::OpenSystemSettings),
            )
        }),
        default_level_title: NotifyLabel::DefaultLevel.text(lang).to_owned(),
        default_levels: options(lang, prefs.default_level, NotifyIntent::DefaultLevel),
        everyone: checkbox(
            NotifyLabel::Everyone,
            prefs.everyone == Switch::On,
            NotifyIntent::ToggleEveryone,
        ),
        replies: checkbox(
            NotifyLabel::Replies,
            prefs.replies == ReplyNotice::On,
            NotifyIntent::ToggleReplies,
        ),
        hide_preview: checkbox(
            NotifyLabel::HidePreview,
            prefs.preview == Preview::Hidden,
            NotifyIntent::TogglePreview,
        ),
        quiet_sounds: quiet_sounds(model, lang),
    }
}

/// The box of the system's "Do not disturb" mode (F344, F349).
fn quiet_sounds(model: &AppModel, lang: Lang) -> SettingToggleView {
    let available = model.quiet_available();
    SettingToggleView {
        label: NotifyLabel::QuietSounds.text(lang).to_owned(),
        on: model.notifications.prefs.quiet_sounds == Switch::On,
        enabled: available,
        note: (!available).then(|| NotifyLabel::Unavailable.text(lang).to_owned()),
        intent: Intent::Notify(NotifyIntent::ToggleQuietSounds),
    }
}

/// The line of the authorization, once the system said it.
fn authorization_line(authorization: Authorization) -> Option<NotifyLabel> {
    match authorization {
        Authorization::Unknown => None,
        Authorization::Undetermined => Some(NotifyLabel::Undetermined),
        Authorization::Granted => Some(NotifyLabel::Granted),
        Authorization::Denied => Some(NotifyLabel::Denied),
        Authorization::Unavailable => Some(NotifyLabel::Unavailable),
    }
}

/// The three levels, `current` selected, each sending `action`.
fn options(lang: Lang, current: Level, action: impl Fn(Level) -> NotifyIntent) -> Vec<LevelOption> {
    Level::ALL
        .into_iter()
        .map(|level| LevelOption {
            label: NotifyLabel::Level(level).text(lang).to_owned(),
            selected: level == current,
            intent: Intent::Notify(action(level)),
        })
        .collect()
}

/// The menu open on the server of `state`, if it is.
pub(super) fn menu(model: &AppModel, state: &ServerState) -> Option<LevelMenuView> {
    let (server, target) = model.notifications.menu?;
    (model.selected() == Some(server)).then_some(())?;
    let levels = model.levels(server);
    let current = match target {
        LevelTarget::Server => levels.server(),
        LevelTarget::Place(place) => levels.place(place, place_kind(state, place)),
    };
    let lang = model.lang();
    Some(LevelMenuView {
        title: NotifyLabel::Menu.text(lang).to_owned(),
        target,
        options: options(lang, current, |level| NotifyIntent::SetLevel(target, level)),
        queues: match target {
            LevelTarget::Server => Vec::new(),
            LevelTarget::Place(place) => queues(state, (server, place), lang),
        },
    })
}

/// Entries that open the queues of a voice channel, one for each that has an
/// item, playing or not (F528); one's own channel or, for an admin, any; none while music and videos are switched off (F542).
fn queues(
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
    lang: Lang,
) -> Vec<(String, Intent)> {
    let known = state.channel(channel);
    let voice = known.is_some_and(|known| matches!(known.kind, ChannelKind::Voice { .. }));
    let on = state.features().playback == FeatureState::Enabled;
    if !voice || !on || !sees_queue(state, channel) {
        return Vec::new();
    }
    let used = |media: &PlaybackMedia| {
        let waits = state.playback_queue(channel, *media);
        state.playing(channel, *media).is_some() || waits.is_some_and(|queue| !queue.is_empty())
    };
    let entry = |media| {
        let open = Intent::PlaybackOrder(server, channel, PlaybackOrder::OpenQueue(media));
        (PlaybackLabel::Queue(media).text(lang).to_owned(), open)
    };
    let kinds = PlaybackMedia::ALL.into_iter();
    kinds.filter(used).map(entry).collect()
}
