//! Mise en forme des messages, en français.

use disvoice_protocol::ChannelFormatting;

use crate::app::FormatButton;
use crate::i18n::formatting::FormattingLabel;

pub(crate) fn label(label: FormattingLabel) -> &'static str {
    match label {
        FormattingLabel::Setting(ChannelFormatting::Enabled) => "Mise en forme : activée",
        FormattingLabel::Setting(ChannelFormatting::Disabled) => "Mise en forme : désactivée",
        FormattingLabel::Button(FormatButton::Bold) => "Gras",
        FormattingLabel::Button(FormatButton::Italic) => "Italique",
        FormattingLabel::Button(FormatButton::Strike) => "Barré",
        FormattingLabel::Button(FormatButton::Code) => "Code",
        FormattingLabel::Button(FormatButton::Quote) => "Citation",
        FormattingLabel::Button(FormatButton::List) => "Liste",
        FormattingLabel::Button(FormatButton::Spoiler) => "Spoiler",
        FormattingLabel::Request => "Mise en forme du canal",
    }
}
