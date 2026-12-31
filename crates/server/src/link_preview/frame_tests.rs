//! The frame of a message with its preview: the heaviest message and the
//! heaviest preview, built as in the protocol tests (V8 and V10).

use disvoice_protocol::*;

use super::*;

const SMILEY: &str = "\u{1F600}";

fn largest_id<M>() -> Id<M> {
    Id::new(u64::MAX).unwrap()
}

fn longest_nickname() -> Nickname {
    Nickname::new(SMILEY.repeat(MAX_NICKNAME_CHARS)).unwrap()
}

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

fn heaviest_files() -> Vec<Attachment> {
    let name = FileName::new(SMILEY.repeat(MAX_FILE_NAME_CHARS)).unwrap();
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

/// A message of `body`, with the heaviest of everything else when `heavy`.
fn message(body: &str, heavy: bool) -> ChatMessage {
    let body = MessageBody::new(body).unwrap();
    let files = if heavy { heaviest_files() } else { Vec::new() };
    let mut content = TextContent::new(Some(body.clone()), files).unwrap();
    let mut reply = None;
    let mut mentions = MentionSet::none();
    if heavy {
        content = content.with_mention_spans(heaviest_spans()).unwrap();
        let quote = QuotedText::new(Some(body), Some(FileName::new("a").unwrap()))
            .unwrap()
            .with_mention_spans(heaviest_spans())
            .unwrap();
        reply = Some(Reply::Available {
            message_id: largest_id(),
            author_id: largest_id(),
            author_nickname: longest_nickname(),
            content: quote.into(),
        });
        let users = (0..MAX_MENTIONS as u64).map(|n| UserId::new(u64::MAX - n).unwrap());
        mentions = MentionSet::Users {
            users: MentionedUsers::new(users.collect()).unwrap(),
        };
    }
    ChatMessage {
        id: largest_id(),
        channel_id: largest_id(),
        author_id: largest_id(),
        author_role: largest_id(),
        author_nickname: longest_nickname(),
        author_avatar: None,
        content: content.into(),
        created_at: Timestamp(i64::MIN),
        edited_at: None,
        mentions,
        reply,
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

fn largest_picture(side: u64) -> PreviewPicture {
    PreviewPicture {
        id: PreviewPictureId::new("p".repeat(MAX_PREVIEW_PICTURE_ID_CHARS)).unwrap(),
        width: PreviewPixels::new(side).unwrap(),
        height: PreviewPixels::new(side).unwrap(),
    }
}

/// The heaviest page preview of a link of 2,000 characters.
fn heaviest_preview(url: &str) -> LinkPreview {
    let label = "a".repeat(63);
    let host = format!("{label}.{label}.{label}.example");
    let address = format!(
        "https://{host}/{}",
        "b".repeat(MAX_PREVIEW_ADDRESS_CHARS - 220)
    );
    LinkPreview::new(
        PreviewUrl::new(url).unwrap(),
        PreviewAddress::new(address).unwrap(),
        PreviewHost::new(host).unwrap(),
        PreviewContent::Page {
            site_name: Some(PreviewLabel::new(SMILEY.repeat(MAX_PREVIEW_LABEL_CHARS)).unwrap()),
            title: PreviewTitle::new(SMILEY.repeat(MAX_PREVIEW_TITLE_CHARS)).unwrap(),
            description: Some(
                PreviewDescription::new(SMILEY.repeat(MAX_PREVIEW_DESCRIPTION_CHARS)).unwrap(),
            ),
            thumbnail: Some(largest_picture(MAX_PREVIEW_THUMBNAIL_PIXELS)),
        },
    )
    .unwrap()
}

fn long_link() -> String {
    let mut link = String::from("https://a.example/");
    while link.chars().count() < MAX_MESSAGE_CHARS {
        link.push_str(SMILEY);
    }
    link
}

/// The heaviest message does not take the heaviest preview; an ordinary
/// message does, even with the longest link.
#[test]
fn only_a_message_with_room_left_takes_its_preview() {
    let link = long_link();
    let mut heavy = message(&link, true);
    heavy.link_preview = Some(heaviest_preview(&link));
    assert!(!fits(&heavy));
    let mut ordinary = message(&link, false);
    ordinary.link_preview = Some(heaviest_preview(&link));
    assert!(fits(&ordinary));
}

/// A message that fits, in a `history` frame with five reactions of the
/// longest emojis, stays within a frame: the envelope kept covers them.
#[test]
fn the_envelope_covers_a_history_of_one_message_and_five_reactions() {
    let longest = emoji_longest();
    let reaction = MessageReaction {
        message_id: largest_id(),
        emoji: longest,
        count: ReactionCount(u32::MAX),
        own: OwnReaction::Reacted,
    };
    let frame = ServerMessage::History(History {
        channel_id: largest_id(),
        messages: Vec::new(),
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: vec![reaction; MAX_REACTION_EMOJIS],
        pins: PinnedMessages::default(),
    });
    let bytes = serde_json::to_vec(&frame).unwrap().len();
    assert!(bytes < ENVELOPE_BYTES, "{bytes} B");
}

/// One of the longest emojis of the table (a couple with skin tones).
fn emoji_longest() -> Emoji {
    let couple =
        "\u{1F9D1}\u{1F3FB}\u{200D}\u{2764}\u{FE0F}\u{200D}\u{1F48B}\u{200D}\u{1F9D1}\u{1F3FC}";
    Emoji::new(couple).unwrap()
}
