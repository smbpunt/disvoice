//! Theme of the server, as it announces it (F506): its identifier alone, the
//! values and the image are followed by `app`.

use disvoice_protocol::{ThemeEvent, ThemeId};

use super::ServerState;

impl ServerState {
    /// Applies a message of protocol 13.
    pub(super) fn theme_event(&mut self, event: &ThemeEvent) {
        match event {
            ThemeEvent::ServerThemeChanged { theme } => self.theme = *theme,
            // Answer to the requester alone, never an announcement.
            ThemeEvent::ServerTheme { .. } => {}
        }
    }

    /// Identifier of the theme of the server, if it has one (F506).
    pub fn server_theme(&self) -> Option<ThemeId> {
        self.theme
    }
}
