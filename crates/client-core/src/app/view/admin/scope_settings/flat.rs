//! The other settings of a place as the tests read them: each dropdown by its
//! name, without where its value comes from.

use disvoice_protocol::SettingsScope;

use super::{FollowedSelectView, PaneView, ScopeSettingsView};
use crate::app::view::SelectView;

/// What the panel shows, once read and on that part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FlatSettings {
    pub(crate) scope: SettingsScope,
    pub(crate) name: String,
    pub(crate) place: String,
    pub(crate) history: SelectView,
    pub(crate) formatting: SelectView,
    pub(crate) keep_files: SelectView,
    pub(crate) keep_messages: SelectView,
    pub(crate) bitrate: Option<SelectView>,
}

impl FlatSettings {
    /// `None` while they are being read, or with the other part shown.
    pub(crate) fn of(view: &ScopeSettingsView) -> Option<Self> {
        let PaneView::Others(others) = &view.content.as_ref().ok()?.pane else {
            return None;
        };
        let select = |setting: &FollowedSelectView| setting.select.clone();
        Some(Self {
            scope: view.scope,
            name: view.name.clone(),
            place: view.place.clone(),
            history: select(&others.history),
            formatting: select(&others.formatting),
            keep_files: select(&others.keep_files),
            keep_messages: select(&others.keep_messages),
            bitrate: others.bitrate.as_ref().map(select),
        })
    }
}
