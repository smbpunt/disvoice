//! "GIF" tab of the admin menu (F251): the rename in progress.

use disvoice_protocol::GifId;

use super::super::super::field_text::FieldText;
use super::super::super::focus::{Form, GifRenaming};

/// State of the tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GifsPanel {
    /// GIF being renamed and the name typed.
    pub(crate) rename: Option<(GifId, FieldText)>,
}

impl GifsPanel {
    /// Form of the tab, for the keyboard (F71).
    pub(super) fn form(&self) -> Form {
        Form::AdminGifs(match self.rename {
            None => GifRenaming::Hidden,
            Some(_) => GifRenaming::Shown,
        })
    }
}
