//! "Channels" tab of the admin menu (F13): fields of the creations, and the
//! settings open.

use disvoice_protocol::CategoryId;

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::focus::{CategoryEntry, Form};
use super::super::super::intent::{Field, SettingsPane};
use super::super::super::model::admin::moves::ChannelOrder;
use super::super::super::view::ChannelKindView;
use super::ScopePanel;

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelsPanel {
    /// Name of a new category, once its field is open (F582).
    pub(crate) new_category: Option<FieldText>,
    pub(crate) new_channel: FieldText,
    pub(crate) new_kind: ChannelKindView,
    pub(crate) new_parent: Option<CategoryId>,
    /// Settings of the server, of a category or of a channel, once open (F583,
    /// F611).
    pub(crate) settings: Option<ScopePanel>,
    /// Part of them that is shown, the same from one place to the next.
    pub(crate) pane: SettingsPane,
    /// List a move was asked on: until the server gives another one, an arrow
    /// would start from a place already left (F581).
    pub(crate) moving: Option<ChannelOrder>,
}

impl ChannelsPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            new_category: None,
            new_channel: FieldText::written("", revisions),
            new_kind: ChannelKindView::Text,
            new_parent: None,
            settings: None,
            pane: SettingsPane::Who,
            moving: None,
        }
    }

    /// Edited field of the tab; `None` if it is not one of its fields, or
    /// not there at the moment.
    pub(super) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        if field == Field::NewCategory {
            self.new_category.as_mut()
        } else if field == Field::NewChannel {
            Some(&mut self.new_channel)
        } else {
            None
        }
    }

    /// Form of the tab, for the keyboard (F71).
    pub(super) fn form(&self) -> Form {
        Form::AdminChannels(match self.new_category {
            None => CategoryEntry::Hidden,
            Some(_) => CategoryEntry::Shown,
        })
    }
}
