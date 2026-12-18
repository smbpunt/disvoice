//! My status menu, on my avatar of the bottom panel (F284).

use disvoice_protocol::Status;

use super::super::model::{AppModel, STATUSES};
use crate::i18n::{Lang, PresenceLabel};

/// My avatar of the bottom panel, which opens the status menu (F284).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMenuView {
    /// Tooltip of the avatar.
    pub tooltip: String,
    /// The four statuses, when the menu is open.
    pub choices: Option<Vec<StatusChoiceView>>,
}

/// A status of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusChoiceView {
    /// Status chosen by a click.
    pub status: Status,
    /// Its name.
    pub label: String,
    /// It is the status chosen now (an automatic "Away" leaves "Online"
    /// chosen, F290).
    pub chosen: bool,
}

/// The menu, open or not.
pub(super) fn menu(model: &AppModel, lang: Lang) -> StatusMenuView {
    let chosen = model.presence.chosen;
    let choices = model.presence.menu.then(|| {
        STATUSES
            .into_iter()
            .map(|status| StatusChoiceView {
                status,
                label: PresenceLabel::Status(status).text(lang).to_owned(),
                chosen: status == chosen,
            })
            .collect()
    });
    StatusMenuView {
        tooltip: PresenceLabel::ChangeStatus.text(lang).to_owned(),
        choices,
    }
}
