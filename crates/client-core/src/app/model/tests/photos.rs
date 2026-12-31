//! Profile pictures in every place (F300): each avatar's member has their
//! picture fetched once, and the view names it once it is in memory.
//! Helpers shared by the other picture tests.

use std::io::Cursor;
use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{
    AvatarId, History, HistoryState, MentionSet, MentionedUsers, ProfileEvent, ServerMessage,
};
use image::{DynamicImage, ImageFormat, RgbImage};

use super::call::{call, in_call};
use super::home::{busy, home};
use super::member_card::{card, open_card};
use super::pins::page;
use super::profile_page::{open, shown};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, message, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, MemberCardIntent};
use crate::app::model::photos::PhotoKey;
use crate::app::model::transfers::TransferEvent;
use crate::app::view::HomePage;
use crate::files::photos::PhotoChange;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId};

pub(super) const SERVER: ServerId = ServerId(1);
/// A member who is not online, author of a message.
pub(super) const CAROL: u64 = 3;

pub(super) fn avatar(id: &str) -> AvatarId {
    AvatarId::new(id).unwrap()
}

pub(super) fn key(id: &str) -> PhotoKey {
    PhotoKey::of(SERVER, &avatar(id))
}

/// A PNG of `width` × `height`.
pub(super) fn picture(width: u32, height: u32) -> Arc<[u8]> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::new(width, height))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner().into()
}

/// The pictures asked for among the effects.
pub(super) fn fetches(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Photo(PhotoChange::Fetch(_, avatar)) => Some(avatar.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// The fetches stopped among the effects.
pub(super) fn cancels(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Photo(PhotoChange::Cancel(_, avatar)) => Some(avatar.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// `user` takes the picture `id`, or none.
pub(super) fn set_avatar(harness: &mut Harness, user_id: u64, id: Option<&str>) -> Vec<Command> {
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::AvatarChanged {
            user_id: user(user_id),
            avatar: id.map(avatar),
        }),
    )
}

/// The session comes back as the link says it: `welcome`, then
/// connected; the pictures asked for.
pub(super) fn back(harness: &mut Harness) -> Vec<String> {
    let mut asked = fetches(&harness.event(SERVER, ServerEventKind::Synchronized));
    let connected = ServerEventKind::Status(ConnectionStatus::Connected);
    asked.extend(fetches(&harness.event(SERVER, connected)));
    asked
}

/// The bytes of picture `id` arrive.
pub(super) fn arrive(harness: &mut Harness, id: &str, bytes: Arc<[u8]>) -> Vec<Command> {
    let event = TransferEvent::PhotoFetched {
        server: SERVER,
        avatar: avatar(id),
        bytes,
    };
    harness.model.transfer_event(event, &harness.states)
}

/// "Un" displayed on "annonces", with a message of carol, who is not
/// online, under the picture "pc"; alice has "pa", bob "pb". Every
/// picture asked for, in order, and arrived.
pub(super) fn pictured() -> (Harness, Vec<String>) {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mut asked = Vec::new();
    asked.extend(fetches(&set_avatar(&mut harness, ME, Some("pa"))));
    asked.extend(fetches(&set_avatar(&mut harness, BOB, Some("pb"))));
    let mut history = page(ANNONCES, (1, 1), HistoryState::Complete);
    if let ServerMessage::History(History { messages, .. }) = &mut history {
        let mut written = message(1, ANNONCES, CAROL);
        written.author_avatar = Some(avatar("pc"));
        *messages = vec![written];
    }
    asked.extend(fetches(&harness.message(SERVER, history)));
    for id in ["pa", "pb", "pc"] {
        asked.extend(fetches(&arrive(&mut harness, id, picture(8, 8))));
    }
    (harness, asked)
}

/// F300: me, the online members, the voice room and the thread's
/// authors on the displayed server, each picture asked for once.
#[test]
fn the_displayed_server_shows_every_picture() {
    let (harness, asked) = pictured();
    assert_eq!(asked, ["pa", "pb", "pc"]);
    let server = harness.server_view();
    assert_eq!(server.me_photo, Some(key("pa")));
    let bob = server.members.members.iter().find(|m| m.user == user(BOB));
    assert_eq!(bob.and_then(|bob| bob.photo.clone()), Some(key("pb")));
    let salon = server.groups.iter().flat_map(|group| &group.channels);
    let salon = salon.into_iter().find(|item| item.id.get() == SALON);
    let face = salon.and_then(|item| item.participants.first());
    assert_eq!(face.and_then(|face| face.photo.clone()), Some(key("pb")));
    let chat = server.chat().cloned().unwrap();
    assert_eq!(chat.messages[0].author_photo, Some(key("pc")));
    // Every picture is offered to the screen once.
    let mut offered: Vec<_> = harness.view().photos.into_iter().map(|(k, _)| k).collect();
    offered.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(offered, [key("pa"), key("pb"), key("pc")]);
}

/// F300, F311: the card, the top bar, the home's live room and the
/// "Profile" tab show the picture of their member.
#[test]
fn the_card_the_home_and_the_profile_show_their_picture() {
    let (mut harness, _) = pictured();
    harness.intent(open_card(BOB));
    assert_eq!(card(&harness).photo, Some(key("pb")));
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    harness.intent(Intent::OpenHome);
    assert_eq!(harness.view().me_photo, Some(key("pa")));
    match home(&harness).page {
        HomePage::Calm(calm) => {
            let face = &calm.live[0].faces[0];
            assert_eq!(face.photo, Some(key("pb")));
        }
        HomePage::Busy(busy) => panic!("calm home expected, got {busy:?}"),
    }
    open(&mut harness);
    assert_eq!(shown(&harness).photo, Some(key("pa")));
}

/// F300: the author of a mention on the home, and the call view's
/// participants.
#[test]
fn the_mentions_and_the_call_show_their_picture() {
    let (mut harness, _) = pictured();
    let mut mention = message(50, DISCUSSION, BOB);
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message: mention });
    harness.intent(Intent::OpenHome);
    assert_eq!(busy(&harness).mentions[0].photo, Some(key("pb")));

    let mut harness = in_call();
    let asked = fetches(&set_avatar(&mut harness, BOB, Some("pb")));
    assert_eq!(asked, ["pb"]);
    arrive(&mut harness, "pb", picture(8, 8));
    let view = call(&harness).unwrap();
    let bob = view.participants.iter().find(|p| p.name == "bob").unwrap();
    assert_eq!(bob.photo, Some(key("pb")));
}

/// F300: a member who appears nowhere on screen is not asked for.
#[test]
fn a_member_not_shown_is_not_asked_for() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::OpenServers);
    assert!(fetches(&set_avatar(&mut harness, BOB, Some("pb"))).is_empty());
}
