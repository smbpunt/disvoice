//! Mise en forme des messages, en anglais.

use disvoice_protocol::ChannelFormatting;

use crate::app::FormatButton;
use crate::i18n::formatting::FormattingLabel;

pub(crate) fn label(label: FormattingLabel) -> &'static str {
    match label {
        FormattingLabel::Setting(ChannelFormatting::Enabled) => "Formatting: on",
        FormattingLabel::Setting(ChannelFormatting::Disabled) => "Formatting: off",
        FormattingLabel::Button(FormatButton::Bold) => "Bold",
        FormattingLabel::Button(FormatButton::Italic) => "Italic",
        FormattingLabel::Button(FormatButton::Strike) => "Strikethrough",
        FormattingLabel::Button(FormatButton::Code) => "Code",
        FormattingLabel::Button(FormatButton::Quote) => "Quote",
        FormattingLabel::Button(FormatButton::List) => "List",
        FormattingLabel::Button(FormatButton::Spoiler) => "Spoiler",
        FormattingLabel::Request => "Channel formatting",
    }
}
