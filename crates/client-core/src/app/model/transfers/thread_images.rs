//! Images attached to the loaded messages of a thread, found by file. One
//! pass over the pictures looks up each of them: the messages are read
//! once, by the first lookup, and not at all without one.

use std::cell::OnceCell;
use std::collections::HashMap;

use disvoice_protocol::{Attachment, ChannelId, ChatMessage, FileId, FileKind};

use crate::state::ServerState;

/// The images of a thread, for one pass: they do not outlive the state
/// they are read from.
pub(super) struct ThreadImages<'a> {
    state: &'a ServerState,
    channel: ChannelId,
    by_file: OnceCell<HashMap<FileId, &'a Attachment>>,
}

impl<'a> ThreadImages<'a> {
    /// Those of the loaded messages of `channel`; nothing is read yet.
    pub(super) fn of(state: &'a ServerState, channel: ChannelId) -> Self {
        Self {
            state,
            channel,
            by_file: OnceCell::new(),
        }
    }

    /// Image `file`, as its first message announces it.
    pub(super) fn find(&self, file: FileId) -> Option<&'a Attachment> {
        self.by_file.get_or_init(|| self.read()).get(&file).copied()
    }

    fn read(&self) -> HashMap<FileId, &'a Attachment> {
        let mut by_file = HashMap::new();
        for message in self.state.messages(self.channel) {
            for attachment in images(message) {
                by_file.entry(attachment.id).or_insert(attachment);
            }
        }
        by_file
    }
}

/// Images of a message, in their order.
pub(super) fn images(message: &ChatMessage) -> impl Iterator<Item = &Attachment> {
    message
        .content
        .attachments()
        .iter()
        .filter(|attachment| match attachment.kind {
            FileKind::Image { .. } => true,
            FileKind::File => false,
        })
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        FileName, FileSize, ImageFormat, PixelSize, Role, ServerMessage, TextContent,
    };

    use super::*;
    use crate::app::model::tests::{ANNONCES, BOB, channel, message, welcome};

    fn file(id: u64, name: &str, kind: FileKind) -> Attachment {
        Attachment {
            id: FileId::new(id).expect("id"),
            name: FileName::new(name).expect("name"),
            size: FileSize::new(4096).expect("size"),
            kind,
        }
    }

    fn photo(id: u64, name: &str) -> Attachment {
        let side = PixelSize::new(400).expect("side");
        let kind = FileKind::Image {
            format: ImageFormat::Png,
            width: side,
            height: side,
        };
        file(id, name, kind)
    }

    /// Messages 1, 2… of "annonces", with these files.
    fn thread(messages: Vec<Vec<Attachment>>) -> ServerState {
        let mut state = ServerState::from_welcome(&welcome("Un", Role::Member));
        for (id, files) in (1..).zip(messages) {
            let mut posted = message(id, ANNONCES, BOB);
            if !files.is_empty() {
                posted.content = TextContent::new(None, files).expect("content").into();
            }
            state.apply(&ServerMessage::MessageCreated { message: posted });
        }
        state
    }

    /// The table answers as reading the messages in order does: the first
    /// message wins, a plain file is not an image.
    #[test]
    fn a_lookup_answers_as_the_messages_in_order_do() {
        let state = thread(vec![
            vec![photo(1, "a.png"), file(2, "notes.pdf", FileKind::File)],
            Vec::new(),
            vec![photo(3, "b.png"), photo(1, "again.png")],
            vec![photo(4, "c.png")],
        ]);
        let messages = state.messages(channel(ANNONCES));
        assert_eq!(messages.len(), 4);
        let table = ThreadImages::of(&state, channel(ANNONCES));
        for id in 1..=5 {
            let id = FileId::new(id).expect("id");
            let read = messages
                .iter()
                .find_map(|message| images(message).find(|image| image.id == id));
            assert_eq!(table.find(id), read, "{id}");
        }
        let first = table.find(FileId::new(1).expect("id"));
        assert_eq!(first.map(|image| image.name.as_str()), Some("a.png"));
    }

    #[test]
    fn the_messages_are_not_read_without_a_lookup() {
        let state = thread(vec![vec![photo(1, "a.png")]]);
        let table = ThreadImages::of(&state, channel(ANNONCES));
        assert!(table.by_file.get().is_none());
        assert!(table.find(FileId::new(9).expect("id")).is_none());
        assert_eq!(table.by_file.get().map(HashMap::len), Some(1));
    }
}
