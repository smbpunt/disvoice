//! "Channels" tab of the admin menu (F13): fields of the creations, rename in
//! progress, and the pure rule of the moves.

use disvoice_protocol::{CategoryId, Position};

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::focus::{Form, Renaming};
use super::super::super::intent::{AdminTarget, Field, Step};
use super::super::super::view::ChannelKindView;

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelsPanel {
    pub(crate) new_category: FieldText,
    pub(crate) new_channel: FieldText,
    pub(crate) new_kind: ChannelKindView,
    pub(crate) new_parent: Option<CategoryId>,
    pub(crate) rename: Option<(AdminTarget, FieldText)>,
}

impl ChannelsPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            new_category: FieldText::written("", revisions),
            new_channel: FieldText::written("", revisions),
            new_kind: ChannelKindView::Text,
            new_parent: None,
            rename: None,
        }
    }

    /// Edited field of the tab; `None` if it is not one of its fields, or
    /// not there at the moment.
    pub(super) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        if field == Field::NewCategory {
            Some(&mut self.new_category)
        } else if field == Field::NewChannel {
            Some(&mut self.new_channel)
        } else if field == Field::Rename {
            self.rename.as_mut().map(|(_, text)| text)
        } else {
            None
        }
    }

    /// Form of the tab, for the keyboard (F71).
    pub(super) fn form(&self) -> Form {
        Form::AdminChannels(match self.rename {
            None => Renaming::Nothing,
            Some((AdminTarget::Category(_), _)) => Renaming::Category,
            Some((AdminTarget::Channel(_), _)) => Renaming::Channel,
        })
    }
}

/// New position of an element of index `index` among `count` neighbors;
/// `None` at the limit.
pub(crate) fn moved(index: usize, count: usize, step: Step) -> Option<Position> {
    let target = match step {
        Step::Down => index.checked_sub(1)?,
        Step::Up => index + 1,
    };
    if target >= count {
        return None;
    }
    u32::try_from(target).ok().map(Position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_stop_at_the_ends() {
        assert_eq!(moved(0, 3, Step::Down), None);
        assert_eq!(moved(0, 3, Step::Up), Some(Position(1)));
        assert_eq!(moved(2, 3, Step::Up), None);
        assert_eq!(moved(2, 3, Step::Down), Some(Position(1)));
    }
}
