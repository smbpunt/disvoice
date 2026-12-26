//! What a launch of the chat is waiting for (F517, F519), over the composer of
//! its chat: a title searched for, its results, the answer of the server. The
//! titles and names come from YouTube: they are drawn as they are, neither
//! formatted nor linked.

use std::time::Duration;

use disvoice_protocol::{ChannelId, PlaybackResult};

use super::super::intent::{Intent, PlaybackIntent};
use super::super::model::AppModel;
use super::super::model::playback::Search;
use super::playback::clock;
use crate::i18n::{PlaybackLabel, PlaybackText};
use crate::servers::ServerId;

/// Shown over the composer, in the chat of the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupView {
    /// "Recherche de « … »…", "Résultats pour « … »", "Lancement en cours…".
    pub text: String,
    /// The results of a title, the best first; empty while it is awaited.
    pub results: Vec<ResultView>,
    /// Closes the results or gives up the search, as Escape does; absent for
    /// a launch that is on its way.
    pub close: Option<Intent>,
    /// The arrows and Enter choose a result: nothing is written in the
    /// composer.
    pub takes_keys: bool,
}

/// A result of a title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultView {
    /// Title on YouTube.
    pub title: String,
    /// Its YouTube channel, and its length.
    pub details: String,
    /// Chosen with the arrows: Enter launches it.
    pub selected: bool,
    /// Launches it.
    pub intent: Intent,
}

/// What waits in this chat; `None` when nothing does.
pub(super) fn view(model: &AppModel, chat: (ServerId, ChannelId)) -> Option<LookupView> {
    let search = model.playback.search.as_ref();
    if let Some(search) = search.filter(|search| search.chat == chat) {
        return Some(searched(model, search));
    }
    model.launches_from(chat).then(|| LookupView {
        text: PlaybackLabel::Launching.text(model.lang()).to_owned(),
        results: Vec::new(),
        close: None,
        takes_keys: false,
    })
}

fn searched(model: &AppModel, search: &Search) -> LookupView {
    let title = search.title.to_string();
    let takes_keys = model.results_take_keys(search.chat);
    let (text, results) = match &search.found {
        None => (PlaybackText::Searching(title), Vec::new()),
        Some(found) => {
            let ranked = found.results.iter().enumerate();
            let rows = ranked.map(|(rank, result)| ResultView {
                title: result.title.to_string(),
                details: details(result),
                selected: takes_keys && rank == found.selected,
                intent: Intent::Playback(PlaybackIntent::PickResult(search.ticket, rank)),
            });
            (PlaybackText::Results(title), rows.collect())
        }
    };
    LookupView {
        text: text.text(model.lang()),
        results,
        close: Some(Intent::Playback(PlaybackIntent::CloseSearch)),
        takes_keys,
    }
}

/// "Une chaîne · 3:32".
fn details(result: &PlaybackResult) -> String {
    let length = Duration::from_millis(result.duration_ms.get());
    format!("{} \u{b7} {}", result.channel, clock(length))
}
