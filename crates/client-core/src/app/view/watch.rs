//! "Watch" and what follows, in the call view (F530 to F538): the buttons, the
//! sentence beside them, the place of the player, the agreement and its line
//! in the settings.

use disvoice_protocol::ChannelId;

use super::super::intent::{Intent, PlaybackIntent};
use super::super::interface_prefs::YoutubeAgreement;
use super::super::model::AppModel;
use super::super::model::playback::{Component, video_of};
use super::super::model::share_viewer::{ViewerMove, ViewerPlace};
use super::super::outside::OutsidePage;
use super::super::states::ServerStates;
use super::super::video_plan::PlayerHidden;
use super::{PlayerStatus, playback};
use crate::i18n::{CommonLabel, Lang, ShareLabel, ViewerLabel, VoiceLabel, WatchLabel};
use crate::servers::ServerId;

/// The video of the channel, for me alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchView {
    /// "Watch", "Join again", "Synchronize again" or "Try again".
    pub main: Option<WatchActionView>,
    /// "Stop watching".
    pub stop: Option<WatchActionView>,
    /// To another window, or back (F535).
    pub moves: Vec<WatchMoveView>,
    /// What to know now: why nothing is seen, or why "Watch" is greyed.
    pub note: Option<String>,
    /// Before "Watch", in the tooltip of the button: a headset is better.
    pub advice: Option<String>,
    /// Help for a component that is missing or does not start (F538).
    pub help: Option<PageLinkView>,
    /// The player has a place in this window, with this text under it: it is
    /// read as long as the player is not there. `None`: no place.
    pub place: Option<String>,
}

/// Button of the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchActionView {
    /// Its label.
    pub label: String,
    /// What it does; `None`: greyed, [`WatchView::note`] says why.
    pub intent: Option<Intent>,
}

/// Button that takes the video to another window, drawn as an icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchMoveView {
    /// Where to.
    pub goes: ViewerMove,
    /// Its tooltip.
    pub label: String,
}

impl WatchMoveView {
    fn new(goes: ViewerMove, lang: Lang) -> Self {
        let label = match goes {
            ViewerMove::OpenWindow => WatchLabel::OpenApart.text(lang),
            ViewerMove::BringBack => ViewerLabel::BringBack.text(lang),
            ViewerMove::ToggleFullscreen => ShareLabel::Fullscreen.text(lang),
            // In fullscreen itself: how to leave it without the button.
            ViewerMove::ExitFullscreen => ViewerLabel::EscapeFullscreen.text(lang),
        };
        Self {
            goes,
            label: label.to_owned(),
        }
    }

    /// What a click sends.
    pub fn intent(&self) -> Intent {
        Intent::Playback(PlaybackIntent::Move(self.goes))
    }
}

/// Outside the call view, a video watched there is paused: what to do (F535).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoReminderView {
    /// "Vidéo en pause chez vous."
    pub text: String,
    /// Back to the call.
    pub back: WatchActionView,
    /// In a window of its own.
    pub apart: WatchActionView,
}

/// Link to a page of [`OutsidePage`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkView {
    /// Its label.
    pub label: String,
    /// Where it goes.
    pub page: OutsidePage,
}

/// The agreement, before anything is loaded (F531).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchAgreementView {
    /// Question.
    pub title: String,
    /// What it means, a sentence each.
    pub sentences: Vec<String>,
    /// Our page, the terms of YouTube, the policy of Google.
    pub links: Vec<PageLinkView>,
    /// Yes: kept, and the video opens.
    pub agree: WatchActionView,
    /// "Cancel": nothing is loaded.
    pub decline: WatchActionView,
}

/// The agreement in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSettingsView {
    /// "YouTube videos".
    pub title: String,
    /// Is it given?
    pub state: String,
    /// Takes it back; `None` if it is not given.
    pub withdraw: Option<WatchActionView>,
    /// Our page.
    pub privacy: PageLinkView,
}

fn action(label: WatchLabel, does: PlaybackIntent, lang: Lang) -> WatchActionView {
    WatchActionView {
        label: label.text(lang).to_owned(),
        intent: Some(Intent::Playback(does)),
    }
}

fn page(label: WatchLabel, page: OutsidePage, lang: Lang) -> PageLinkView {
    PageLinkView {
        label: label.text(lang).to_owned(),
        page,
    }
}

/// For the voice channel of the call view; nothing without a video.
pub(super) fn view(
    model: &AppModel,
    states: &dyn ServerStates,
    channel: (ServerId, ChannelId),
) -> Option<WatchView> {
    video_of(channel, states)?;
    let lang = model.lang();
    Some(match playback::status(model, states) {
        None | Some(PlayerStatus::AwaitsAgreement) => offer(model, states, channel),
        Some(status) => match model.playback.place() {
            ViewerPlace::Call => watched(status, ViewerPlace::Call, lang),
            place @ (ViewerPlace::Window | ViewerPlace::Fullscreen(_)) => elsewhere(place, lang),
        },
    })
}

/// In the call, while another window carries the player.
fn elsewhere(place: ViewerPlace, lang: Lang) -> WatchView {
    let (said, back, label) = if place.fullscreen() {
        let label = ShareLabel::ExitFullscreen.text(lang);
        (
            WatchLabel::ShownFullscreen,
            ViewerMove::ExitFullscreen,
            label,
        )
    } else {
        let label = ViewerLabel::BringBack.text(lang);
        (WatchLabel::ShownApart, ViewerMove::BringBack, label)
    };
    WatchView {
        main: Some(WatchActionView {
            intent: Some(Intent::Playback(PlaybackIntent::Move(back))),
            label: label.to_owned(),
        }),
        stop: Some(action(WatchLabel::Stop, PlaybackIntent::Stop, lang)),
        moves: Vec::new(),
        note: Some(note(said, lang)),
        advice: None,
        help: None,
        place: None,
    }
}

/// The player is off the screen because the call is: how to see it.
pub(super) fn reminder(model: &AppModel, states: &dyn ServerStates) -> Option<VideoReminderView> {
    let hidden = PlayerStatus::Hidden(PlayerHidden::CallNotShown);
    if playback::status(model, states) != Some(hidden) {
        return None;
    }
    let lang = model.lang();
    let apart = PlaybackIntent::Move(ViewerMove::OpenWindow);
    Some(VideoReminderView {
        text: note(WatchLabel::PausedOutside, lang),
        back: WatchActionView {
            label: VoiceLabel::BackToCall.text(lang).to_owned(),
            intent: Some(Intent::OpenCall),
        },
        apart: action(WatchLabel::OpenApart, apart, lang),
    })
}

/// "Watch", and why it is greyed.
fn offer(model: &AppModel, states: &dyn ServerStates, channel: (ServerId, ChannelId)) -> WatchView {
    let lang = model.lang();
    let missing = match model.playback.component {
        Component::Usable | Component::Faltering => None,
        Component::Missing => Some(WatchLabel::ComponentMissing),
        Component::NotStarting => Some(WatchLabel::ComponentNotStarting),
    };
    let linked = model.voice_place(states) == Some(channel);
    let greyed = missing.or((!linked).then_some(WatchLabel::JoinFirst));
    let mut main = action(WatchLabel::Watch, PlaybackIntent::Watch, lang);
    main.intent.take_if(|_| greyed.is_some());
    let help = page(WatchLabel::ComponentHelp, OutsidePage::WebComponent, lang);
    WatchView {
        main: Some(main),
        stop: None,
        moves: Vec::new(),
        advice: greyed
            .is_none()
            .then(|| note(WatchLabel::HeadsetAdvised, lang)),
        note: greyed.map(|label| note(label, lang)),
        help: missing.map(|_| help),
        place: None,
    }
}

fn note(label: WatchLabel, lang: Lang) -> String {
    label.text(lang).to_owned()
}

/// "Watch" was clicked: what is there, and what to do, in the window that
/// carries the player.
pub(super) fn watched(status: PlayerStatus, place: ViewerPlace, lang: Lang) -> WatchView {
    let (said, main) = match status {
        PlayerStatus::Hidden(PlayerHidden::NoRoom) if place == ViewerPlace::Call => {
            let apart = PlaybackIntent::Move(ViewerMove::OpenWindow);
            let apart = (WatchLabel::OpenApart, apart);
            (Some(WatchLabel::NoRoom), Some(apart))
        }
        PlayerStatus::Hidden(PlayerHidden::NoRoom) => (Some(WatchLabel::NoRoomApart), None),
        // Its place is known at the next draw.
        PlayerStatus::Hidden(PlayerHidden::NotLaid)
        | PlayerStatus::Loading
        | PlayerStatus::AwaitsAgreement => (Some(WatchLabel::Loading), None),
        PlayerStatus::Hidden(
            PlayerHidden::Overlay
            | PlayerHidden::WindowReduced
            | PlayerHidden::BehindFullscreen
            | PlayerHidden::UnderWindow
            | PlayerHidden::CallNotShown,
        ) => (Some(WatchLabel::Covered), None),
        PlayerStatus::NeedsClick => (Some(WatchLabel::NeedsClick), None),
        PlayerStatus::Playing => (None, None),
        PlayerStatus::Alone => (
            Some(WatchLabel::Alone),
            Some((WatchLabel::Rejoin, PlaybackIntent::Rejoin)),
        ),
        PlayerStatus::Behind => (
            Some(WatchLabel::Behind),
            Some((WatchLabel::Resynchronize, PlaybackIntent::Resynchronize)),
        ),
        PlayerStatus::Refused => (Some(WatchLabel::Refused), None),
        PlayerStatus::Broken => (
            Some(WatchLabel::Broken),
            Some((WatchLabel::Retry, PlaybackIntent::Watch)),
        ),
    };
    // Nothing to show there: the others take the room.
    let over = matches!(status, PlayerStatus::Refused | PlayerStatus::Broken);
    let moves: &[_] = match place {
        ViewerPlace::Call if over => &[],
        ViewerPlace::Call => &[ViewerMove::OpenWindow, ViewerMove::ToggleFullscreen],
        ViewerPlace::Window if over => &[ViewerMove::BringBack],
        ViewerPlace::Window => &[ViewerMove::ToggleFullscreen, ViewerMove::BringBack],
        ViewerPlace::Fullscreen(_) => &[ViewerMove::ExitFullscreen],
    };
    // Not twice: it may be the main button.
    let main_move = main.map(|(_, does)| does);
    let moves = moves.iter().copied();
    let moves = moves.filter(|goes| main_move != Some(PlaybackIntent::Move(*goes)));
    let said = said.map(|label| note(label, lang));
    WatchView {
        moves: moves.map(|goes| WatchMoveView::new(goes, lang)).collect(),
        main: main.map(|(label, does)| action(label, does, lang)),
        stop: Some(action(WatchLabel::Stop, PlaybackIntent::Stop, lang)),
        place: (!over).then(|| said.clone().unwrap_or_default()),
        note: said,
        advice: None,
        help: None,
    }
}

/// The agreement (F531), while it is asked for.
pub(super) fn agreement(model: &AppModel) -> Option<WatchAgreementView> {
    model.playback.asked?;
    let lang = model.lang();
    let sentences = [
        WatchLabel::AgreementAddress,
        WatchLabel::AgreementCookies,
        WatchLabel::AgreementKept,
    ];
    Some(WatchAgreementView {
        title: WatchLabel::AgreementTitle.text(lang).to_owned(),
        sentences: sentences.map(|label| note(label, lang)).into(),
        links: vec![
            page(WatchLabel::PrivacyPage, OutsidePage::Privacy, lang),
            page(WatchLabel::YoutubeTerms, OutsidePage::YoutubeTerms, lang),
            page(WatchLabel::GooglePrivacy, OutsidePage::GooglePrivacy, lang),
        ],
        agree: action(WatchLabel::Agree, PlaybackIntent::Agree, lang),
        decline: WatchActionView {
            label: CommonLabel::Cancel.text(lang).to_owned(),
            intent: Some(Intent::Playback(PlaybackIntent::Decline)),
        },
    })
}

/// Its line in the settings.
pub(super) fn settings(model: &AppModel) -> WatchSettingsView {
    let lang = model.lang();
    let (state, given) = match model.interface.youtube {
        YoutubeAgreement::Given => (WatchLabel::SettingsGiven, true),
        YoutubeAgreement::NotGiven => (WatchLabel::SettingsNotGiven, false),
    };
    let withdraw = action(
        WatchLabel::Withdraw,
        PlaybackIntent::WithdrawAgreement,
        lang,
    );
    WatchSettingsView {
        title: WatchLabel::SettingsTitle.text(lang).to_owned(),
        state: note(state, lang),
        withdraw: given.then_some(withdraw),
        privacy: page(WatchLabel::PrivacyPage, OutsidePage::Privacy, lang),
    }
}
