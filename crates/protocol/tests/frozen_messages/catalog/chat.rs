//! Messages of the chat, in every shape.

use disvoice_protocol::*;

use super::Examples;
use super::shared::*;

/// A short message of yesterday, without anything that can be left out.
pub fn plain(number: u64) -> ChatMessage {
    ChatMessage {
        id: id(number),
        channel_id: id(4),
        author_id: id(7),
        author_nickname: text("camille"),
        author_avatar: None,
        author_role: id(4),
        content: MessageContent::Text(TextContent::text(text("Bonjour !"))),
        created_at: later(0),
        edited_at: None,
        mentions: MentionSet::Users {
            users: MentionedUsers::new(Vec::new()).unwrap(),
        },
        reply: None,
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

fn with(content: MessageContent) -> ChatMessage {
    ChatMessage {
        content,
        ..plain(90)
    }
}

/// A message with everything that one can have.
pub fn full(number: u64) -> ChatMessage {
    let attachment = |(number, name, kind)| Attachment {
        id: id(number),
        name: text(name),
        size: int(123_456),
        kind,
    };
    let attachments = [
        (41, "notes.txt", FileKind::File),
        (42, "a.png", image(ImageFormat::Png)),
        (43, "b.jpg", image(ImageFormat::Jpeg)),
        (44, "c.webp", image(ImageFormat::Webp)),
        (45, "d.gif", image(ImageFormat::Gif)),
    ];
    let attachments = attachments.into_iter().map(attachment).collect();
    let content = TextContent::new(Some(text("@sacha regarde")), attachments).unwrap();
    let content = content.with_mention_spans(spans()).unwrap();
    ChatMessage {
        id: id(number),
        author_avatar: Some(text("a7")),
        content: MessageContent::Text(content),
        edited_at: Some(later(5_000)),
        mentions: MentionSet::Users {
            users: MentionedUsers::new(ids(&[8])).unwrap(),
        },
        reply: Some(reply(QuotedText::text(text("Alors ?")))),
        pin: PinState::Pinned,
        link_preview: Some(page()),
        ..plain(number)
    }
}

fn spans() -> MentionSpans {
    MentionSpans::new(vec![MentionSpan {
        start: int(0),
        length: int(6),
        user_id: id(8),
        nickname: text("sacha"),
    }])
    .unwrap()
}

fn reply(quoted: QuotedText) -> Reply {
    Reply::Available {
        message_id: id(88),
        author_id: id(8),
        author_nickname: text("sacha"),
        content: QuotedContent::Text(quoted),
    }
}

fn picture(number: &str) -> PreviewPicture {
    PreviewPicture {
        id: text(number),
        width: int(320),
        height: int(180),
    }
}

fn preview(content: PreviewContent) -> LinkPreview {
    LinkPreview::new(
        PreviewUrl::new("https://exemple.example/article?n=1").unwrap(),
        PreviewAddress::new("https://exemple.example/article").unwrap(),
        PreviewHost::new("exemple.example").unwrap(),
        content,
    )
    .unwrap()
}

/// Preview of a page, with everything.
pub fn page() -> LinkPreview {
    preview(PreviewContent::Page {
        site_name: Some(text("Exemple")),
        title: text("Un article"),
        description: Some(text("Ce qu'il raconte.")),
        thumbnail: Some(picture("p1")),
    })
}

/// Previews of every kind.
pub fn previews() -> Examples<LinkPreview> {
    vec![
        ("page", page()),
        (
            "bare page",
            preview(PreviewContent::Page {
                site_name: None,
                title: text("Un article"),
                description: None,
                thumbnail: None,
            }),
        ),
        (
            "video",
            preview(PreviewContent::Video {
                title: text("Une vidéo"),
                author: Some(text("Une chaîne")),
                thumbnail: Some(picture("p2")),
            }),
        ),
        (
            "bare video",
            preview(PreviewContent::Video {
                title: text("Une vidéo"),
                author: None,
                thumbnail: None,
            }),
        ),
        (
            "image",
            preview(PreviewContent::Image {
                thumbnail: picture("p3"),
                picture: picture("p4"),
            }),
        ),
    ]
}

fn entry(media: PlaybackMedia, outcome: PlaybackOutcome) -> PlaybackNote {
    PlaybackNote::Entry(EntryNote {
        media,
        video_id: text("abcdefghijk"),
        title: text("Une valse"),
        outcome,
    })
}

fn playlist(title: Option<&str>) -> PlaybackNote {
    PlaybackNote::Playlist(PlaylistNote {
        media: PlaybackMedia::Music,
        playlist_id: text("PL0123456789"),
        title: title.map(text),
        added: int(12),
    })
}

/// A message of each shape.
pub fn shapes() -> Examples<ChatMessage> {
    let played = |note| with(MessageContent::Playback(note));
    let answering = |reply| ChatMessage {
        reply: Some(reply),
        ..plain(90)
    };
    let quoting = |content| {
        answering(Reply::Available {
            message_id: id(88),
            author_id: id(8),
            author_nickname: text("sacha"),
            content,
        })
    };
    let file = TextContent::new(
        None,
        vec![Attachment {
            id: id(41),
            name: text("notes.txt"),
            size: int(1),
            kind: FileKind::File,
        }],
    );
    let mentioned = QuotedText::text(text("@sacha ?"));
    let mentioned = mentioned.with_mention_spans(spans()).unwrap();
    let quoted_file = QuotedText::new(None, Some(text("notes.txt"))).unwrap();
    let (music, video) = (PlaybackMedia::Music, PlaybackMedia::Video);
    vec![
        ("plain", plain(90)),
        ("full", full(90)),
        ("a file alone", with(MessageContent::Text(file.unwrap()))),
        (
            "for everyone",
            ChatMessage {
                mentions: MentionSet::Everyone,
                ..plain(90)
            },
        ),
        ("launched", played(entry(music, PlaybackOutcome::Launched))),
        ("blocked", played(entry(video, PlaybackOutcome::Blocked))),
        ("live", played(entry(video, PlaybackOutcome::Live))),
        ("failed", played(entry(music, PlaybackOutcome::Failed))),
        (
            "launched, with everything",
            ChatMessage {
                content: MessageContent::Playback(entry(music, PlaybackOutcome::Launched)),
                ..full(90)
            },
        ),
        ("playlist", played(playlist(Some("Mes valses")))),
        (
            "playlist, with everything",
            ChatMessage {
                content: MessageContent::Playback(playlist(Some("Mes valses"))),
                ..full(90)
            },
        ),
        ("playlist without title", played(playlist(None))),
        ("reply to a lost message", answering(Reply::Unavailable)),
        ("reply to a mention", answering(reply(mentioned))),
        ("reply to a file", answering(reply(quoted_file))),
        (
            "reply to a piece of music",
            quoting(QuotedContent::Playback(entry(
                music,
                PlaybackOutcome::Launched,
            ))),
        ),
        (
            "reply to a playlist",
            quoting(QuotedContent::Playback(playlist(Some("Mes valses")))),
        ),
        (
            "reply to a playlist without title",
            quoting(QuotedContent::Playback(playlist(None))),
        ),
    ]
}
