//! Mise en forme des messages, en français.

use disvoice_protocol::ChannelFormatting;

use crate::i18n::formatting::FormattingLabel;

pub(crate) fn label(label: FormattingLabel) -> &'static str {
    match label {
        FormattingLabel::Setting(ChannelFormatting::Enabled) => "Mise en forme : activée",
        FormattingLabel::Setting(ChannelFormatting::Disabled) => "Mise en forme : désactivée",
        FormattingLabel::Request => "Mise en forme du canal",
    }
}
