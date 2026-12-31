//! The heaviest frames that carry a message of version 8: 2,000 four-byte
//! characters, 100 spans with the longest nicknames, 5 images, 50 mentioned
//! users, a quote of the same kind and, in `history`, 5 reactions.

use crate::*;

/// The longest nickname, in four-byte characters.
fn longest_nickname() -> Nickname {
    Nickname::new("😀".repeat(MAX_NICKNAME_CHARS)).unwrap()
}

/// The largest identifier the server gives: it counts from 1, and one million
/// messages per second would take 285 years to go beyond.
const LARGEST_GIVEN: u64 = (1 << 53) - 1;

fn id<M>(value: u64) -> Id<M> {
    Id::new(value).unwrap()
}

/// 100 spans of 20 characters side by side, up to the 2,000th character:
/// the largest `start` and `length` numbers with the longest nicknames.
fn heaviest_spans(largest: u64) -> MentionSpans {
    let spans = (0..MAX_MENTION_SPANS as u64)
        .map(|n| MentionSpan {
            start: SpanStart::new(n * 20).unwrap(),
            length: SpanLength::new(20).unwrap(),
            user_id: id(largest),
            nickname: longest_nickname(),
        })
        .collect();
    MentionSpans::new(spans).unwrap()
}

/// 5 images whose names have 255 four-byte characters.
fn heaviest_files(largest: u64) -> Vec<Attachment> {
    let name = FileName::new("😀".repeat(MAX_FILE_NAME_CHARS)).unwrap();
    (0..MAX_ATTACHMENTS as u64)
        .map(|n| Attachment {
            id: id(largest - n),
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
fn heaviest_message(largest: u64) -> ChatMessage {
    let longest = MessageBody::new("😀".repeat(MAX_MESSAGE_CHARS)).unwrap();
    let files = heaviest_files(largest);
    let first_name = files.first().map(|file| file.name.clone());
    let content = TextContent::new(Some(longest.clone()), files)
        .unwrap()
        .with_mention_spans(heaviest_spans(largest))
        .unwrap();
    let quote = QuotedText::new(Some(longest), first_name)
        .unwrap()
        .with_mention_spans(heaviest_spans(largest))
        .unwrap();
    let mentioned = (0..MAX_MENTIONS as u64).map(|n| id(largest - n)).collect();
    ChatMessage {
        id: id(largest),
        channel_id: id(largest),
        author_id: id(largest),
        author_nickname: longest_nickname(),
        author_avatar: Some(AvatarId::new("a".repeat(MAX_AVATAR_ID_CHARS)).unwrap()),
        author_role: RoleId::new(4).unwrap(),
        content: content.into(),
        created_at: Timestamp(i64::MIN),
        edited_at: Some(Timestamp(i64::MIN)),
        mentions: MentionSet::Users {
            users: MentionedUsers::new(mentioned).unwrap(),
        },
        reply: Some(Reply::Available {
            message_id: id(largest),
            author_id: id(largest),
            author_nickname: longest_nickname(),
            content: quote.into(),
        }),
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

/// The 5 longest emojis of the table, as reactions of the message.
fn heaviest_reactions(largest: u64) -> Vec<MessageReaction> {
    let mut emojis: Vec<&str> = emojis::iter().map(|emoji| emoji.as_str()).collect();
    emojis.sort_by_key(|emoji| std::cmp::Reverse(emoji.len()));
    emojis
        .into_iter()
        .take(MAX_REACTION_EMOJIS)
        .map(|emoji| MessageReaction {
            message_id: id(largest),
            emoji: Emoji::new(emoji).unwrap(),
            count: ReactionCount(u32::MAX),
            own: OwnReaction::Reacted,
        })
        .collect()
}

/// As many pinned messages as a page can name.
fn every_pin(largest: u64) -> PinnedMessages {
    let ids = (0..HISTORY_PAGE_SIZE as u64).map(|n| id(largest - n));
    PinnedMessages::new(ids.collect()).unwrap()
}

fn bytes(message: &ServerMessage) -> usize {
    serde_json::to_string(message).unwrap().len()
}

/// The heaviest page of one message, with these pinned ones.
fn heaviest_page(largest: u64, pins: PinnedMessages) -> ServerMessage {
    ServerMessage::History(History {
        channel_id: id(largest),
        messages: vec![heaviest_message(largest)],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: heaviest_reactions(largest),
        pins,
    })
}

/// `message_created` and a one-message `history` page fit in a frame; the
/// page goes beyond `MAX_PAGE_BYTES`, which the server's page cut handles
/// (T104). Run with `--nocapture` for the sizes.
#[test]
fn heaviest_message_frames_fit() {
    let created = bytes(&ServerMessage::MessageCreated {
        message: heaviest_message(u64::MAX),
    });
    let page = bytes(&heaviest_page(u64::MAX, PinnedMessages::default()));
    println!(
        "message_created: {created} B, history: {page} B, \
         MAX_FRAME_BYTES: {MAX_FRAME_BYTES} B, MAX_PAGE_BYTES: {MAX_PAGE_BYTES} B"
    );
    assert!(created <= MAX_FRAME_BYTES, "message_created: {created} B");
    assert!(page <= MAX_FRAME_BYTES, "history: {page} B");
}

/// F218: 50 pinned messages more still fit, with the identifiers a server can
/// really give: with those of 20 digits, the frame would be 758 bytes too
/// long.
#[test]
fn the_heaviest_page_fits_with_every_pinned_message() {
    let page = bytes(&heaviest_page(LARGEST_GIVEN, every_pin(LARGEST_GIVEN)));
    assert!(page <= MAX_FRAME_BYTES, "history: {page} B");
}
