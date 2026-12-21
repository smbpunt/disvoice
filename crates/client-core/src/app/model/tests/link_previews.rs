//! Link previews seen by the model (F384 to F396, F415, F418): the card
//! under its message, arrived live without moving the thread, hidden by a
//! spoiler, by "Hide link previews" or by the server, and the warning
//! before opening its address.

mod excerpts;
mod hiding;
mod pictures;
mod spoilers;
mod warning;

use disvoice_protocol::{
    ChatMessage, LinkPreview, LinkPreviewEvent, MessageBody, MessageContent, PreviewContent,
    PreviewLabel, PreviewTitle, Role, ServerMessage,
};

use super::{ANNONCES, BOB, Harness, channel, message, message_id};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, LinkPreviewIntent, PictureIntent};
use crate::app::view::{
    CardThumbnailView, LinkPreviewView, MessageView, PictureMotion, PreviewCardView,
    PreviewImageView, ThumbnailView,
};
use crate::files::picture_id::PictureId;
use crate::servers::ServerId;
use crate::state::preview_fixtures::{image, page, picture, preview, video};

const SERVER: ServerId = ServerId(1);

/// Address of the previews of these tests.
const URL: &str = "https://exemple.fr/a";

fn harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness
}

/// Message `id` from bob in "annonces", the displayed channel.
fn written(id: u64, body: &str) -> ChatMessage {
    let mut sent = message(id, ANNONCES, BOB);
    sent.content = MessageContent::text(MessageBody::new(body).unwrap());
    sent
}

/// Bob writes `body` (message `id`) in "annonces".
fn post(harness: &mut Harness, id: u64, body: &str) -> Vec<Command> {
    let sent = written(id, body);
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent })
}

/// The server adds `preview` to message `id` of "annonces".
fn add(harness: &mut Harness, id: u64, preview: LinkPreview) -> Vec<Command> {
    let event = LinkPreviewEvent::LinkPreviewAdded {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
        preview,
    };
    harness.message(SERVER, ServerMessage::LinkPreview(event))
}

fn shown(harness: &Harness, id: u64) -> MessageView {
    harness
        .server_view()
        .chat()
        .expect("displayed chat")
        .messages
        .iter()
        .find(|message| message.id == message_id(id))
        .cloned()
        .expect("displayed message")
}

/// Bob's message 10 in "annonces", saying `body`, with the preview of
/// [`URL`].
fn with_preview(body: &str) -> Harness {
    let mut harness = harness();
    post(&mut harness, 10, body);
    add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    harness
}

/// Does message 10 show a preview?
fn visible(harness: &Harness) -> bool {
    shown(harness, 10).link_preview.is_some()
}

fn card(harness: &Harness, id: u64) -> Option<PreviewCardView> {
    match shown(harness, id).link_preview? {
        LinkPreviewView::Card(card) => Some(card),
        LinkPreviewView::Image(image) => panic!("card expected, got {image:?}"),
    }
}

/// A picture of the server, by its identifier.
fn served(id: &str) -> PictureId {
    PictureId::Preview(picture(id, 1, 1).id)
}

/// F384: a page shows its site, title, description, real domain and the
/// box of its thumbnail, empty until it arrives (F388); its click asks to
/// open it (F387).
#[test]
fn a_page_shows_its_card() {
    let mut harness = harness();
    post(&mut harness, 10, URL);
    add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    let card = card(&harness, 10).expect("card");
    assert_eq!(card.site.as_deref(), Some("Exemple"));
    assert_eq!(card.title, "Un titre");
    assert_eq!(card.description.as_deref(), Some("Une description."));
    assert_eq!(card.author, None);
    assert_eq!(card.host, "exemple.fr");
    let thumbnail = CardThumbnailView {
        server: SERVER,
        picture: served("t1"),
        width: 80,
        height: 60,
        bytes: None,
    };
    assert_eq!(card.thumbnail, Some(thumbnail));
    assert_eq!(
        card.open,
        Intent::LinkPreview(LinkPreviewIntent::Ask(message_id(10)))
    );
}

/// F385: a video shows "YouTube", its title and its channel.
#[test]
fn a_video_shows_youtube_and_its_channel() {
    let mut harness = harness();
    let url = "https://www.youtube.com/watch?v=abc";
    post(&mut harness, 10, url);
    add(&mut harness, 10, video(url, "www.youtube.com", "Un clip"));
    let card = card(&harness, 10).expect("card");
    assert_eq!(card.site.as_deref(), Some("YouTube"));
    assert_eq!(card.title, "Un clip");
    assert_eq!(card.author.as_deref(), Some("Une chaîne"));
    assert_eq!(card.description, None);
    assert_eq!(card.host, "www.youtube.com");
}

/// F386: the image of a direct link takes the place of the card, drawn as
/// an attached image in the box of the thread's images (F240), its name
/// the domain of the link; a click opens the viewer on it.
#[test]
fn a_direct_image_replaces_the_card() {
    let mut harness = harness();
    let url = "https://exemple.fr/chat.png";
    post(&mut harness, 10, url);
    add(&mut harness, 10, image(url, "exemple.fr"));
    assert_eq!(
        shown(&harness, 10).link_preview,
        Some(LinkPreviewView::Image(PreviewImageView {
            image: crate::app::view::PictureView {
                server: SERVER,
                picture: served("t3"),
                name: "exemple.fr".to_owned(),
                width: 400,
                height: 200,
                motion: PictureMotion::Still,
                thumbnail: ThumbnailView::Waiting,
                animation: None,
                open: Intent::Files(FilesIntent::Pictures(PictureIntent::OpenPreview(
                    message_id(10)
                ))),
            },
        }))
    );
}

/// F391: the message shows at once; the preview joins it live, changes
/// nothing else of the thread and asks for no scroll; removed, it goes.
#[test]
fn a_preview_arrives_live_without_moving_the_thread() {
    let mut harness = harness();
    post(&mut harness, 9, "avant");
    post(&mut harness, 10, URL);
    post(&mut harness, 11, "après");
    let before = harness.server_view().chat().cloned().expect("chat");
    assert_eq!(shown(&harness, 10).link_preview, None);
    let commands = add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    assert!(commands.is_empty(), "{commands:?}");
    let after = harness.server_view().chat().cloned().expect("chat");
    assert_eq!(after.scroll, before.scroll, "no scroll asked");
    let changed: Vec<_> = before
        .messages
        .iter()
        .zip(after.messages.iter())
        .filter(|(old, new)| old != new)
        .map(|(_, new)| new.id)
        .collect();
    assert_eq!(changed, [message_id(10)], "only its message changes");
    let mut without = shown(&harness, 10);
    without.link_preview = None;
    assert_eq!(&without, &before.messages[1], "only by its preview");
    harness.message(
        SERVER,
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved {
            channel_id: channel(ANNONCES),
            message_id: message_id(10),
        }),
    );
    assert_eq!(shown(&harness, 10).link_preview, None);
    // The banner and the cue of a removal by an admin are T149's.
    let moderated = LinkPreviewEvent::LinkPreviewModerated {
        channel_id: channel(ANNONCES),
        message_id: message_id(10),
    };
    assert!(
        harness
            .message(SERVER, ServerMessage::LinkPreview(moderated))
            .is_empty()
    );
}

/// F415: every text of a preview is shown character for character, with
/// nothing clickable but the card itself and no mention: no unread
/// message, no mention and no cue comes from it.
#[test]
fn the_texts_of_a_preview_stay_plain() {
    let mut harness = harness();
    let hostile = "**gras** @tous @alice :smile: ||x|| https://evil.example <b>";
    post(&mut harness, 10, URL);
    let unread = harness.states.servers.get(&SERVER).map(|state| {
        (
            state.total_unread(),
            state.unread_mentions(channel(ANNONCES)),
        )
    });
    let content = PreviewContent::Page {
        site_name: Some(PreviewLabel::new(hostile).unwrap()),
        title: PreviewTitle::new(hostile).unwrap(),
        description: Some(disvoice_protocol::PreviewDescription::new(hostile).unwrap()),
        thumbnail: None,
    };
    let commands = add(&mut harness, 10, preview((URL, URL), "exemple.fr", content));
    assert!(commands.is_empty(), "no cue nor notification: {commands:?}");
    let card = card(&harness, 10).expect("card");
    assert_eq!(card.title, hostile);
    assert_eq!(card.site.as_deref(), Some(hostile));
    assert_eq!(card.description.as_deref(), Some(hostile));
    assert!(!shown(&harness, 10).mentions_me);
    let after = harness.states.servers.get(&SERVER).map(|state| {
        (
            state.total_unread(),
            state.unread_mentions(channel(ANNONCES)),
        )
    });
    assert_eq!(after, unread);
}

/// F418: the card shows the host of the link, apart from the name the page
/// gives itself.
#[test]
fn the_card_shows_the_real_domain() {
    let mut harness = harness();
    let url = "https://evil.example/login";
    post(&mut harness, 10, url);
    let content = PreviewContent::Page {
        site_name: Some(PreviewLabel::new("PayPal").unwrap()),
        title: PreviewTitle::new("PayPal").unwrap(),
        description: None,
        thumbnail: None,
    };
    add(
        &mut harness,
        10,
        preview((url, url), "evil.example", content),
    );
    let card = card(&harness, 10).expect("card");
    assert_eq!(card.site.as_deref(), Some("PayPal"));
    assert_eq!(card.host, "evil.example");
}

/// A message of the history arrives with its preview (F391).
#[test]
fn a_message_of_the_history_comes_with_its_preview() {
    let mut harness = harness();
    let mut carried = written(10, URL);
    carried.link_preview = Some(page(URL, "exemple.fr", "Un titre"));
    harness.message(
        SERVER,
        ServerMessage::History {
            channel_id: channel(ANNONCES),
            messages: vec![carried],
            older: disvoice_protocol::HistoryState::Complete,
            newer: disvoice_protocol::HistoryState::Complete,
            reactions: Vec::new(),
        },
    );
    assert_eq!(
        card(&harness, 10).map(|card| card.title).as_deref(),
        Some("Un titre")
    );
}
