//! A click on a GIF of the picker (F250): `send_gif` in the displayed
//! channel, a message of its own whose GIF is the file, as a reply if a
//! "Reply to" strip is shown. The draft does not move. Once the server
//! accepted, the strip used by this reply goes and the picker closes;
//! refused, both stay and the banner says why. One send at a time: a
//! double click sends one GIF. The server judges the right to send files,
//! the quotas and the state of the library.

use disvoice_protocol::{ChannelId, ClientMessage, FileRequest, GifId, MessageId, SendGif};

use super::Owner;
use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::model::AppModel;
use crate::app::states::ServerStates;
use crate::servers::ServerId;

impl AppModel {
    /// Sends a GIF of the picker's list.
    pub(super) fn send_gif(&mut self, gif: GifId, states: &dyn ServerStates) -> Vec<Command> {
        let shown = self
            .files
            .gifs
            .browse
            .as_ref()
            .filter(|browse| browse.owner == Owner::Picker)
            .filter(|browse| browse.items.iter().any(|item| item.id == gif))
            .map(|browse| browse.server);
        let (Some(server), Some((at, channel_id))) = (shown, self.current()) else {
            return Vec::new();
        };
        if at != server || self.files.gifs.sending {
            return Vec::new();
        }
        self.files.gifs.sending = true;
        let reply_to = self.composer.replying().map(|target| target.message);
        let message = ClientMessage::Files(FileRequest::SendGif(SendGif {
            channel_id,
            gif_id: gif,
            reply_to,
        }));
        let why = GifRequest::Send {
            channel: channel_id,
            reply_to,
        };
        let mut commands = vec![Command::Request {
            server,
            message,
            purpose: Purpose::Gif(why),
        }];
        commands.extend(self.return_to_latest(server, channel_id, states));
        commands
    }

    /// The server accepted the GIF: in its channel, if still displayed, the
    /// strip of its reply goes and the picker closes.
    pub(super) fn gif_sent(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        reply_to: Option<MessageId>,
    ) {
        if self.current() != Some((server, channel)) {
            return;
        }
        let replying = self.composer.replying().map(|target| target.message);
        if reply_to.is_some() && replying == reply_to {
            self.composer.cancel_reply();
        }
        if self
            .reacting
            .picker
            .as_ref()
            .is_some_and(|picker| picker.gifs())
        {
            self.reacting.close_picker();
        }
    }
}
