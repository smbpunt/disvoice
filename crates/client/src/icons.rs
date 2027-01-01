//! Icons of the Lucide set (https://lucide.dev, ISC license, text in
//! `assets/icons/LICENSE`) and application logo (F163), embedded in
//! the binary by `include_bytes!`: GPUI reads them through this source, nothing
//! is read from disk (F139, F140).

use std::borrow::Cow;

use disvoice_client_core::app::{FormatButton, MessageAction, VideoButton, VoiceIcon};
use gpui::{AssetSource, SharedString};

const MIC: &str = "icons/mic.svg";
const MIC_OFF: &str = "icons/mic-off.svg";
pub(crate) const HEADPHONES: &str = "icons/headphones.svg";
const HEADPHONE_OFF: &str = "icons/headphone-off.svg";
/// Priority speaker (F439).
const MEGAPHONE: &str = "icons/megaphone.svg";
/// Previous image of the viewer (F242).
pub(crate) const CHEVRON_LEFT: &str = "icons/chevron-left.svg";
/// House of the top row of a server, back to the home (F589).
pub(crate) const HOUSE: &str = "icons/house.svg";
/// Logo of the top bar (F163, F164): the sound bars, in the
/// text color.
pub(crate) const LOGO_BARS: &str = "logo/bars.svg";
/// Logo: the dot, in the accent color.
pub(crate) const LOGO_DOT: &str = "logo/dot.svg";

/// Star of a "Vos serveurs" card, empty and filled (F175).
pub(crate) const STAR: &str = "icons/star.svg";
pub(crate) const STAR_FILLED: &str = "icons/star-filled.svg";
/// Folder expanded and collapsed (F176).
pub(crate) const CHEVRON_DOWN: &str = "icons/chevron-down.svg";
pub(crate) const CHEVRON_RIGHT: &str = "icons/chevron-right.svg";
/// Menu of a folder (F176).
pub(crate) const ELLIPSIS: &str = "icons/ellipsis.svg";
/// "Nouveau dossier" (F176).
pub(crate) const FOLDER_PLUS: &str = "icons/folder-plus.svg";
/// Voice channel chat, opened from the call view (F184).
pub(crate) const MESSAGE_SQUARE: &str = "icons/message-square.svg";
/// Back to the call view from the voice channel chat (R7).
pub(crate) const PHONE: &str = "icons/phone.svg";
/// Gear of the settings page (F61, R2).
pub(crate) const SETTINGS: &str = "icons/settings.svg";
/// Emoji button of the composer (F203).
pub(crate) const SMILE: &str = "icons/smile.svg";
/// "+" of the composer, which attaches files (F266).
pub(crate) const PLUS: &str = "icons/plus.svg";
/// Arrow of a downloaded file's card: shows it in its folder (F269).
pub(crate) const REVEAL: &str = "icons/arrow-up-right.svg";
/// Pinned: button of the chat header, mark and pin line
/// of the thread (F218, F219).
pub(crate) const PIN: &str = "icons/pin.svg";
/// Magnifier of the search bar, in the top row (F220).
pub(crate) const SEARCH: &str = "icons/search.svg";
/// Crossed bell of a place set to « Rien » (F343).
pub(crate) const BELL_OFF: &str = "icons/bell-off.svg";
/// Window buttons drawn by the client on Windows (F228): minimise,
/// maximise, restore, close.
pub(crate) const WINDOW_MINIMIZE: &str = "icons/minus.svg";
pub(crate) const WINDOW_MAXIMIZE: &str = "icons/square.svg";
pub(crate) const WINDOW_RESTORE: &str = "icons/copy.svg";
pub(crate) const WINDOW_CLOSE: &str = "icons/x.svg";
/// Takes an item out of a queue (F567), the same cross.
pub(crate) const REMOVE: &str = WINDOW_CLOSE;

/// Buttons of the composer toolbar (F195).
const BOLD: &str = "icons/bold.svg";
const ITALIC: &str = "icons/italic.svg";
const STRIKETHROUGH: &str = "icons/strikethrough.svg";
const CODE: &str = "icons/code.svg";
const QUOTE: &str = "icons/quote.svg";
const LIST: &str = "icons/list.svg";
const EYE_OFF: &str = "icons/eye-off.svg";
/// « Voir comme », on a row of the administration (F610).
pub(crate) const SEE_AS: &str = "icons/eye.svg";

/// Sound of a watched share, on and off (F463).
const VOLUME: &str = "icons/volume-2.svg";
const VOLUME_OFF: &str = "icons/volume-x.svg";
/// A video large, or all the same size (F462).
const ENLARGE: &str = "icons/maximize-2.svg";
const GRID: &str = "icons/layout-grid.svg";

/// Commands of the watched share reduced to their icon (F263): "Plein
/// écran".
pub(crate) const FULLSCREEN: &str = "icons/maximize.svg";
/// "Quitter le plein écran".
pub(crate) const EXIT_FULLSCREEN: &str = "icons/minimize.svg";
/// "Ouvrir dans une fenêtre".
pub(crate) const OPEN_WINDOW: &str = "icons/external-link.svg";
/// "Ne plus regarder", the drawing of [`EYE_OFF`].
pub(crate) const STOP_WATCHING: &str = EYE_OFF;
/// "Masquer" of my own share (F459): put away, as a window is.
const HIDE_OWN: &str = WINDOW_MINIMIZE;
/// Webcams of the call, shown and hidden (F478).
pub(crate) const VIDEO: &str = "icons/video.svg";
pub(crate) const VIDEO_OFF: &str = "icons/video-off.svg";

/// Actions of a message: hover bar and menu (F226, F227). React and Pin
/// reuse [`SMILE`] and [`PIN`]; "Copier le texte" reuses the Lucide "copy"
/// drawing of [`WINDOW_RESTORE`], embedded once.
const REPLY: &str = "icons/reply.svg";
/// Pencil of the edit of a message (F226) and of the names changed in place
/// (F568).
pub(crate) const PENCIL: &str = "icons/pencil.svg";
const PIN_OFF: &str = "icons/pin-off.svg";
pub(crate) const COPY: &str = WINDOW_RESTORE;
pub(crate) const TRASH: &str = "icons/trash-2.svg";
/// Kicks a member (F570).
pub(crate) const KICK: &str = "icons/user-x.svg";
/// Bans a member (F585).
pub(crate) const BAN: &str = "icons/ban.svg";
/// Red check of the second press of a trash (F569).
pub(crate) const CHECK: &str = "icons/check.svg";
/// Gives a value back to what is above (F612).
pub(crate) const GIVE_BACK: &str = "icons/undo-2.svg";
/// Category of the "Canaux" tab (D47).
pub(crate) const LAYERS: &str = "icons/layers.svg";
/// Handle of a row that is dragged to another place (F581).
pub(crate) const GRIP: &str = "icons/grip-vertical.svg";

/// Embedded files, by path.
const EMBEDDED: [(&str, &[u8]); 55] = [
    (GIVE_BACK, include_bytes!("../assets/icons/undo-2.svg")),
    (LAYERS, include_bytes!("../assets/icons/layers.svg")),
    (GRIP, include_bytes!("../assets/icons/grip-vertical.svg")),
    (MEGAPHONE, include_bytes!("../assets/icons/megaphone.svg")),
    (BELL_OFF, include_bytes!("../assets/icons/bell-off.svg")),
    (MIC, include_bytes!("../assets/icons/mic.svg")),
    (SMILE, include_bytes!("../assets/icons/smile.svg")),
    (PLUS, include_bytes!("../assets/icons/plus.svg")),
    (REVEAL, include_bytes!("../assets/icons/arrow-up-right.svg")),
    (MIC_OFF, include_bytes!("../assets/icons/mic-off.svg")),
    (HEADPHONES, include_bytes!("../assets/icons/headphones.svg")),
    (
        HEADPHONE_OFF,
        include_bytes!("../assets/icons/headphone-off.svg"),
    ),
    (
        CHEVRON_LEFT,
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    (HOUSE, include_bytes!("../assets/icons/house.svg")),
    (LOGO_BARS, include_bytes!("../assets/logo/bars.svg")),
    (LOGO_DOT, include_bytes!("../assets/logo/dot.svg")),
    (STAR, include_bytes!("../assets/icons/star.svg")),
    (
        STAR_FILLED,
        include_bytes!("../assets/icons/star-filled.svg"),
    ),
    (
        CHEVRON_DOWN,
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        CHEVRON_RIGHT,
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (ELLIPSIS, include_bytes!("../assets/icons/ellipsis.svg")),
    (
        FOLDER_PLUS,
        include_bytes!("../assets/icons/folder-plus.svg"),
    ),
    (
        MESSAGE_SQUARE,
        include_bytes!("../assets/icons/message-square.svg"),
    ),
    (PHONE, include_bytes!("../assets/icons/phone.svg")),
    (SETTINGS, include_bytes!("../assets/icons/settings.svg")),
    (BOLD, include_bytes!("../assets/icons/bold.svg")),
    (ITALIC, include_bytes!("../assets/icons/italic.svg")),
    (
        STRIKETHROUGH,
        include_bytes!("../assets/icons/strikethrough.svg"),
    ),
    (CODE, include_bytes!("../assets/icons/code.svg")),
    (QUOTE, include_bytes!("../assets/icons/quote.svg")),
    (LIST, include_bytes!("../assets/icons/list.svg")),
    (EYE_OFF, include_bytes!("../assets/icons/eye-off.svg")),
    (SEE_AS, include_bytes!("../assets/icons/eye.svg")),
    (PIN, include_bytes!("../assets/icons/pin.svg")),
    (SEARCH, include_bytes!("../assets/icons/search.svg")),
    (WINDOW_MINIMIZE, include_bytes!("../assets/icons/minus.svg")),
    (
        WINDOW_MAXIMIZE,
        include_bytes!("../assets/icons/square.svg"),
    ),
    (WINDOW_RESTORE, include_bytes!("../assets/icons/copy.svg")),
    (WINDOW_CLOSE, include_bytes!("../assets/icons/x.svg")),
    (REPLY, include_bytes!("../assets/icons/reply.svg")),
    (PENCIL, include_bytes!("../assets/icons/pencil.svg")),
    (PIN_OFF, include_bytes!("../assets/icons/pin-off.svg")),
    (CHECK, include_bytes!("../assets/icons/check.svg")),
    (KICK, include_bytes!("../assets/icons/user-x.svg")),
    (BAN, include_bytes!("../assets/icons/ban.svg")),
    (TRASH, include_bytes!("../assets/icons/trash-2.svg")),
    (VOLUME, include_bytes!("../assets/icons/volume-2.svg")),
    (VOLUME_OFF, include_bytes!("../assets/icons/volume-x.svg")),
    (ENLARGE, include_bytes!("../assets/icons/maximize-2.svg")),
    (VIDEO, include_bytes!("../assets/icons/video.svg")),
    (VIDEO_OFF, include_bytes!("../assets/icons/video-off.svg")),
    (GRID, include_bytes!("../assets/icons/layout-grid.svg")),
    (FULLSCREEN, include_bytes!("../assets/icons/maximize.svg")),
    (
        EXIT_FULLSCREEN,
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        OPEN_WINDOW,
        include_bytes!("../assets/icons/external-link.svg"),
    ),
];

/// Source of the interface files, given to GPUI at launch.
pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(EMBEDDED
            .iter()
            .chain(&crate::site_icons::EMBEDDED)
            .chain(&crate::playback_icons::EMBEDDED)
            .chain(&crate::notice_icons::EMBEDDED)
            .find(|(embedded, _)| *embedded == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(EMBEDDED
            .iter()
            .chain(&crate::site_icons::EMBEDDED)
            .chain(&crate::playback_icons::EMBEDDED)
            .chain(&crate::notice_icons::EMBEDDED)
            .filter(|(embedded, _)| embedded.starts_with(path))
            .map(|(embedded, _)| SharedString::from(*embedded))
            .collect())
    }
}

/// Path of a microphone, headset or priority speaker icon, for `gpui::svg`.
pub(crate) fn path(icon: VoiceIcon) -> &'static str {
    match icon {
        VoiceIcon::Mic => MIC,
        VoiceIcon::MicOff => MIC_OFF,
        VoiceIcon::Headphones => HEADPHONES,
        VoiceIcon::HeadphoneOff => HEADPHONE_OFF,
        VoiceIcon::Megaphone => MEGAPHONE,
    }
}

/// Icon of a toolbar button (F195).
pub(crate) fn format(button: FormatButton) -> &'static str {
    match button {
        FormatButton::Bold => BOLD,
        FormatButton::Italic => ITALIC,
        FormatButton::Strike => STRIKETHROUGH,
        FormatButton::Code => CODE,
        FormatButton::Quote => QUOTE,
        FormatButton::List => LIST,
        FormatButton::Spoiler => EYE_OFF,
    }
}

/// Icon of an action of a message (F226).
pub(crate) fn message_action(action: MessageAction) -> &'static str {
    match action {
        MessageAction::React => SMILE,
        MessageAction::Reply => REPLY,
        MessageAction::Edit => PENCIL,
        MessageAction::Pin => PIN,
        MessageAction::Unpin => PIN_OFF,
        MessageAction::CopyText => COPY,
        MessageAction::RemovePreview => EYE_OFF,
        MessageAction::Delete => TRASH,
    }
}

/// Icon of a button of a watched video (F462, F463): what it does, except
/// the sound, whose icon says how it is.
pub(crate) fn video_button(button: VideoButton) -> &'static str {
    match button {
        VideoButton::Mute => VOLUME,
        VideoButton::Unmute => VOLUME_OFF,
        VideoButton::Enlarge => ENLARGE,
        VideoButton::Grid => GRID,
        VideoButton::Fullscreen => FULLSCREEN,
        VideoButton::ExitFullscreen => EXIT_FULLSCREEN,
        VideoButton::OpenWindow => OPEN_WINDOW,
        VideoButton::Stop => STOP_WATCHING,
        VideoButton::Hide => HIDE_OWN,
    }
}

#[cfg(test)]
mod tests;
