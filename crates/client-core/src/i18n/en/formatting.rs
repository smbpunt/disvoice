//! Mise en forme des messages, en anglais.

use disvoice_protocol::ChannelFormatting;

use crate::i18n::formatting::FormattingLabel;

pub(crate) fn label(label: FormattingLabel) -> &'static str {
    match label {
        FormattingLabel::Setting(ChannelFormatting::Enabled) => "Formatting: on",
        FormattingLabel::Setting(ChannelFormatting::Disabled) => "Formatting: off",
        FormattingLabel::Request => "Channel formatting",
    }
}
