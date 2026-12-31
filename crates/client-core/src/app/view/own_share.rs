//! My own share as I see it in the call (F459), and who watches a share, told
//! to the one who shares and to the admins (F460).

use disvoice_protocol::UserId;

use super::super::model::{AppModel, OwnShare};
use super::super::states::ServerStates;
use super::share_types::{ViewerFeed, ViewerView};
use super::voice::nickname;
use crate::app::model::share_viewer::ViewerPlace;
use crate::i18n::{Lang, ShareLabel, ShareText};
use crate::media::VideoId;
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// How many watch the share of `sharer`, and who. The server tells it to the
/// sharer and the admins only; `None` for the others, a demoted admin
/// included.
pub(super) fn watchers(model: &AppModel, state: &ServerState, sharer: UserId) -> Option<String> {
    if sharer != state.user_id() && !state.may(ServerRight::ModerateVoice) {
        return None;
    }
    let watchers = state.share_watchers(sharer).iter();
    let names = watchers.map(|user| nickname(state, *user)).collect();
    Some(ShareText::Watchers(names).text(model.lang()))
}

/// My share as a tile of the call view: no sound, nothing asked of the server
/// for it. `None`: nothing goes out from here, or I hid it.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ViewerView> {
    let shared = model.share.outgoing.live()?;
    if model.share.own == OwnShare::Hidden {
        return None;
    }
    let (server, _) = model.share.place?;
    let state = states.state(server)?;
    let lang = model.lang();
    let title = ShareLabel::OwnTitle(shared.source).text(lang).to_owned();
    Some(ViewerView {
        watchers: watchers(model, state, state.user_id()),
        ..own(server, VideoId::share(state.user_id()), title, lang)
    })
}

/// My webcam at my place in the call (F480), the same way. `None`: it is off,
/// or I hid it.
pub(super) fn webcam(model: &AppModel, states: &dyn ServerStates) -> Option<ViewerView> {
    let video = model.own_webcam(states)?;
    let (server, _) = model.share.place?;
    let name = nickname(states.state(server)?, video.user);
    Some(own(server, video, name, model.lang()))
}

fn own(server: ServerId, video: VideoId, title: String, lang: Lang) -> ViewerView {
    ViewerView {
        server,
        video,
        feed: ViewerFeed::Own,
        title,
        waiting: false,
        status: None,
        watchers: None,
        sound: None,
        large: false,
        slow: false,
        drawn: None,
        place: ViewerPlace::Call,
        bubble: None,
        fullscreen_button: String::new(),
        window_title: String::new(),
        reminder: None,
        window: None,
        lang,
    }
}
