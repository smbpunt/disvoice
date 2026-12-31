//! What takes two presses, line by line (those of the administration tabs
//! are in [`super::tabs`]): where it
//! is shown, what it sends, and what makes it go.

use crate::state::Role;
use disvoice_protocol::{
    AvatarId, ClientMessage, ConversationChange, DirectEvent, DirectRequest, LinkPreviewEvent,
    LinkPreviewRequest, PlaybackRequest, ProfileEvent, ProfileRequest, ServerMessage,
};

use super::super::alerts::role;
use super::super::direct::groups::{GROUP, in_group, our_group, trio};
use super::super::direct::participants::menu_of;
use super::super::direct::place;
use super::super::link_previews::removal::written_by;
use super::super::member_card::{SERVER, card, link, open_with, profile};
use super::super::member_card_admin::admin;
use super::super::replies::created;
use super::super::server_photo::{dialog, photo_changed};
use super::super::{
    ANNONCES, BOB, Harness, ME, channel, message, message_id, pins, playback, profile_autosave,
    profile_page, themes, user,
};
use crate::app::arming::ArmTarget;
use crate::app::command::Command;
use crate::app::intent::{Intent, MessageMenuIntent, ServerPhotoIntent};
use crate::app::view::{ActionEffect, ConfirmView, MessageAction};
use crate::state::conversations::fixtures::update_of;

/// A line of the table.
pub(super) struct Line {
    pub(super) name: &'static str,
    /// On screen, and possible.
    pub(super) ready: fn() -> Harness,
    /// Its trash, entry, button or icon.
    pub(super) shown: fn(&Harness) -> Option<ConfirmView>,
    pub(super) question: &'static str,
    /// Is this what the second press does?
    pub(super) goes: fn(&Command) -> bool,
    /// Another took it away, replaced it, or took my right.
    pub(super) gone: fn(&mut Harness),
    /// In a menu, which stays open after the first press and closes after
    /// the second one.
    pub(super) in_menu: bool,
}

/// The message of `command`, if it is a request.
pub(super) fn asked(command: &Command) -> Option<&ClientMessage> {
    match command {
        Command::Request { message, .. } => Some(message),
        _ => None,
    }
}

fn entry(harness: &Harness, id: u64, wanted: MessageAction) -> Option<ConfirmView> {
    let menu = pins::shown(harness, id).menu?;
    let entry = menu.into_iter().find(|entry| entry.action == wanted)?;
    match entry.effect {
        ActionEffect::Confirm(view) => Some(view),
        ActionEffect::Send(_) | ActionEffect::Copy(_) => panic!("one press is enough"),
    }
}

fn menu_open(mut harness: Harness, id: u64) -> Harness {
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Open(message_id(id))));
    harness
}

pub(super) fn bob_card() -> Harness {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness
}

fn picture_changed(harness: &mut Harness, who: u64) {
    let event = ProfileEvent::AvatarChanged {
        user_id: user(who),
        avatar: Some(AvatarId::new("other").unwrap()),
    };
    harness.message(SERVER, ServerMessage::Profile(event));
}

pub(super) fn demoted(harness: &mut Harness) {
    harness.message(SERVER, role(ME, Role::Member));
}

fn messages() -> [Line; 3] {
    [
        Line {
            name: "message",
            ready: || {
                let mut harness = pins::opened(Role::Member);
                created(&mut harness, message(201, ANNONCES, ME));
                menu_open(harness, 201)
            },
            shown: |harness| entry(harness, 201, MessageAction::Delete),
            question: "Supprimer ?",
            goes: |command| {
                matches!(asked(command), Some(ClientMessage::DeleteMessage { message_id: id, .. })
                    if *id == message_id(201))
            },
            gone: |harness| {
                let deleted = ServerMessage::MessageDeleted {
                    channel_id: channel(ANNONCES),
                    message_id: message_id(201),
                };
                harness.message(SERVER, deleted);
            },
            in_menu: true,
        },
        Line {
            name: "preview",
            ready: || menu_open(written_by(ME, Role::Member), 10),
            shown: |harness| entry(harness, 10, MessageAction::RemovePreview),
            question: "Retirer ?",
            goes: |command| {
                let request = LinkPreviewRequest::RemoveLinkPreview {
                    message_id: message_id(10),
                };
                asked(command) == Some(&ClientMessage::LinkPreview(request))
            },
            gone: |harness| {
                let removed = LinkPreviewEvent::LinkPreviewRemoved {
                    channel_id: channel(ANNONCES),
                    message_id: message_id(10),
                };
                harness.message(SERVER, ServerMessage::LinkPreview(removed));
            },
            in_menu: true,
        },
        Line {
            name: "participant of a group",
            ready: || {
                let mut harness = in_group(ME);
                let open = menu_of(&harness, BOB).unwrap().open;
                harness.intent(open);
                harness
            },
            shown: |harness| menu_of(harness, BOB)?.remove,
            question: "Retirer ?",
            goes: |command| {
                let request = DirectRequest::RemoveParticipant {
                    channel_id: place(GROUP),
                    user_id: user(BOB),
                };
                asked(command) == Some(&ClientMessage::Direct(request))
            },
            gone: |harness| {
                let update = update_of(
                    &our_group(ME),
                    vec![trio().remove(0), trio().remove(2)],
                    (user(ME), None),
                    ConversationChange::Left { user_id: user(BOB) },
                );
                let event = DirectEvent::ConversationUpdated(update);
                harness.message(SERVER, ServerMessage::Direct(event));
            },
            in_menu: true,
        },
    ]
}

fn pictures() -> [Line; 3] {
    [
        Line {
            name: "my picture",
            ready: profile_autosave::with_photo,
            shown: |harness| profile_page::mine(harness).photo?.remove,
            question: "Supprimer ?",
            goes: |command| removes_picture_of(command, ME),
            gone: |harness| picture_changed(harness, ME),
            in_menu: false,
        },
        Line {
            name: "picture of a member",
            ready: bob_card,
            shown: |harness| card(harness).remove_photo,
            question: "Supprimer ?",
            goes: |command| removes_picture_of(command, BOB),
            gone: |harness| picture_changed(harness, BOB),
            in_menu: false,
        },
        Line {
            name: "picture of the server",
            ready: || {
                let mut harness = admin();
                photo_changed(&mut harness, Some("s1"));
                harness.intent(Intent::ServerPhoto(ServerPhotoIntent::Open(SERVER)));
                harness
            },
            shown: |harness| dialog(harness)?.remove,
            question: "Supprimer ?",
            goes: |command| {
                asked(command) == Some(&ClientMessage::Direct(DirectRequest::RemoveServerPhoto))
            },
            gone: |harness| {
                photo_changed(harness, Some("s2"));
            },
            in_menu: false,
        },
    ]
}

fn removes_picture_of(command: &Command, who: u64) -> bool {
    let request = ProfileRequest::RemoveAvatar { user_id: user(who) };
    asked(command) == Some(&ClientMessage::Profile(request))
}

fn card_lines() -> [Line; 3] {
    [
        Line {
            name: "tagline of a member",
            ready: bob_card,
            shown: |harness| card(harness).remove_tagline,
            question: "Supprimer ?",
            goes: |command| {
                let request = ProfileRequest::ClearTagline { user_id: user(BOB) };
                asked(command) == Some(&ClientMessage::Profile(request))
            },
            gone: demoted,
            in_menu: false,
        },
        Line {
            name: "link of a member",
            ready: bob_card,
            shown: |harness| card(harness).links[1].remove.clone(),
            question: "Supprimer ?",
            goes: |command| {
                let request = ProfileRequest::RemoveLink {
                    user_id: user(BOB),
                    link: link(disvoice_protocol::LinkSite::Steam, "bobby"),
                };
                asked(command) == Some(&ClientMessage::Profile(request))
            },
            gone: demoted,
            in_menu: false,
        },
        Line {
            name: "kick",
            ready: bob_card,
            shown: |harness| card(harness).admin?.kick,
            question: "Expulser ?",
            goes: |command| asked(command) == Some(&ClientMessage::Kick { user_id: user(BOB) }),
            gone: |harness| {
                let left = ServerMessage::UserDisconnected { user_id: user(BOB) };
                harness.message(SERVER, left);
            },
            in_menu: false,
        },
    ]
}

fn others() -> [Line; 3] {
    [
        Line {
            name: "imported theme",
            ready: themes::with_a_theme,
            shown: |harness| themes::tab(harness).imported.first()?.remove.clone(),
            question: "Supprimer ?",
            goes: |command| matches!(command, Command::ForgetTheme(_)),
            gone: |harness| {
                let trash = themes::tab(harness).imported[0].remove.clone();
                let Some(ArmTarget::ImportedTheme(theme)) = trash.map(|trash| trash.target) else {
                    panic!("a theme to remove");
                };
                harness.model.theme_forgotten(theme, Ok(()));
                harness.intent(Intent::HoverNotice(false));
            },
            in_menu: false,
        },
        Line {
            name: "queue",
            ready: playback::queue_orders::with_a_queue,
            shown: |harness| playback::queue_orders::shown(harness)?.buttons.clear,
            question: "Vider ?",
            goes: |command| {
                matches!(
                    asked(command),
                    Some(ClientMessage::Playback(
                        PlaybackRequest::ClearPlaybackQueue { .. }
                    ))
                )
            },
            gone: demoted,
            in_menu: false,
        },
        Line {
            name: "all that plays",
            ready: playback::queue_orders::with_a_queue,
            shown: |harness| playback::queue_orders::shown(harness)?.buttons.stop,
            question: "Tout arrêter ?",
            goes: |command| {
                matches!(
                    asked(command),
                    Some(ClientMessage::Playback(
                        PlaybackRequest::StopPlayback { .. }
                    ))
                )
            },
            gone: demoted,
            in_menu: false,
        },
    ]
}

pub(super) fn lines() -> impl Iterator<Item = Line> {
    let (first, last) = (messages().into_iter(), others().into_iter());
    let tabs = super::tabs::lines().into_iter();
    let others = first.chain(pictures()).chain(card_lines()).chain(last);
    others.chain(tabs)
}
