//! The heaviest frames that carry a message of version 8: 2,000 four-byte
//! characters, 100 spans with the longest nicknames, 5 images, 50 mentioned
//! users, a quote of the same kind and, in `history`, 5 reactions.

use crate::*;

/// The longest nickname, in four-byte characters.
fn longest_nickname() -> Nickname {
    Nickname::new("😀".repeat(MAX_NICKNAME_CHARS)).unwrap()
}

/// The largest identifier.
fn largest_id<M>() -> Id<M> {
    Id::new(u64::MAX).unwrap()
}

/// 100 spans of 20 characters side by side, up to the 2,000th character:
/// the largest `start` and `length` numbers with the longest nicknames.
fn heaviest_spans() -> MentionSpans {
    let spans = (0..MAX_MENTION_SPANS as u64)
        .map(|n| MentionSpan {
            start: SpanStart::new(n * 20).unwrap(),
            length: SpanLength::new(20).unwrap(),
            user_id: largest_id(),
            nickname: longest_nickname(),
        })
        .collect();
    MentionSpans::new(spans).unwrap()
}

/// 5 images whose names have 255 four-byte characters.
fn heaviest_files() -> Vec<Attachment> {
    let name = FileName::new("😀".repeat(MAX_FILE_NAME_CHARS)).unwrap();
    (0..MAX_ATTACHMENTS as u64)
        .map(|n| Attachment {
            id: FileId::new(u64::MAX - n).unwrap(),
            name: name.clone(),
            size: FileSize::new(MAX_FILE_BYTES).unwrap(),
            kind: FileKind::Image {
                format: ImageFormat::Webp,
                width: PixelSize::new(MAX_PIXEL_SIZE).unwrap(),
                height: PixelSize::new(MAX_PIXEL_SIZE).unwrap(),
            },
        })
        .collect()
}

/// The heaviest message a server can send.
fn heaviest_message() -> ChatMessage {
    let longest = MessageBody::new("😀".repeat(MAX_MESSAGE_CHARS)).unwrap();
    let files = heaviest_files();
    let first_name = files.first().map(|file| file.name.clone());
    let content = TextContent::new(Some(longest.clone()), files)
        .unwrap()
        .with_mention_spans(heaviest_spans())
        .unwrap();
    let quote = QuotedText::new(Some(longest), first_name)
        .unwrap()
        .with_mention_spans(heaviest_spans())
        .unwrap();
    let mentioned = (0..MAX_MENTIONS as u64)
        .map(|n| UserId::new(u64::MAX - n).unwrap())
        .collect();
    ChatMessage {
        id: largest_id(),
        channel_id: largest_id(),
        author_id: largest_id(),
        author_nickname: longest_nickname(),
        author_avatar: Some(AvatarId::new("a".repeat(MAX_AVATAR_ID_CHARS)).unwrap()),
        content: content.into(),
        created_at: Timestamp(i64::MIN),
        edited_at: Some(Timestamp(i64::MIN)),
        mentions: MentionSet::Users {
            users: MentionedUsers::new(mentioned).unwrap(),
        },
        reply: Some(Reply::Available {
            message_id: largest_id(),
            author_id: largest_id(),
            author_nickname: longest_nickname(),
            content: quote.into(),
        }),
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

/// The 5 longest emojis of the table, as reactions of the message.
fn heaviest_reactions() -> Vec<MessageReaction> {
    let mut emojis: Vec<&str> = emojis::iter().map(|emoji| emoji.as_str()).collect();
    emojis.sort_by_key(|emoji| std::cmp::Reverse(emoji.len()));
    emojis
        .into_iter()
        .take(MAX_REACTION_EMOJIS)
        .map(|emoji| MessageReaction {
            message_id: largest_id(),
            emoji: Emoji::new(emoji).unwrap(),
            count: ReactionCount(u32::MAX),
            own: OwnReaction::Reacted,
        })
        .collect()
}

fn bytes(message: &ServerMessage) -> usize {
    serde_json::to_string(message).unwrap().len()
}

/// `message_created` and a one-message `history` page fit in a frame; the
/// page goes beyond `MAX_PAGE_BYTES`, which the server's page cut handles
/// (T104). Run with `--nocapture` for the sizes.
#[test]
fn heaviest_message_frames_fit() {
    let created = bytes(&ServerMessage::MessageCreated {
        message: heaviest_message(),
    });
    let page = bytes(&ServerMessage::History {
        channel_id: largest_id(),
        messages: vec![heaviest_message()],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: heaviest_reactions(),
    });
    println!(
        "message_created: {created} B, history: {page} B, \
         MAX_FRAME_BYTES: {MAX_FRAME_BYTES} B, MAX_PAGE_BYTES: {MAX_PAGE_BYTES} B"
    );
    assert!(created <= MAX_FRAME_BYTES, "message_created: {created} B");
    assert!(page <= MAX_FRAME_BYTES, "history: {page} B");
}
