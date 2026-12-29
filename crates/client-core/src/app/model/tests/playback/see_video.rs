//! The way from the note of a video to the video (F539, F563): on which
//! message, for whom, and where it leads.

use disvoice_protocol::{
    ChannelAudience, ChatMessage, EntryNote, History, HistoryState, MessageContent, PinState,
    PinnedMessages, PlaybackCount, PlaybackNote, PlaybackOutcome, PlaylistId, PlaylistNote,
};

use super::super::alerts::{JEUX, cues, with_voice_channel};
use super::super::call::call;
use super::super::{ANNONCES, message, message_id, welcome};
use super::super::{pins, search};
use super::*;
use crate::app::model::share_viewer::ViewerMove;
use crate::app::view::SeeVideoView;
use crate::state::ServerState;

const VIDEO: PlaybackMedia = PlaybackMedia::Video;

/// Note of the video that plays, among others of the same video.
const NOTE: u64 = 202;

fn note(id: u64, playlist: bool) -> ChatMessage {
    let (media, title) = (VIDEO, PreviewTitle::new("Un titre").unwrap());
    let note = if playlist {
        PlaybackNote::Playlist(PlaylistNote {
            media,
            playlist_id: PlaylistId::new("PLqW3eRtY").unwrap(),
            title: Some(title),
            added: PlaybackCount::new(2).unwrap(),
        })
    } else {
        PlaybackNote::Entry(EntryNote {
            media,
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title,
            outcome: PlaybackOutcome::Launched,
        })
    };
    ChatMessage {
        content: MessageContent::Playback(note),
        pin: PinState::Pinned,
        ..message(id, ANNONCES, BOB)
    }
}

/// "annonces" is shown with three notes in its history, no video plays.
fn chat_of(rig: &mut Rig) {
    rig.intent(Intent::SelectChannel(channel(ANNONCES)));
    rig.message(ServerMessage::History(History {
        channel_id: channel(ANNONCES),
        messages: vec![note(203, false), note(NOTE, false), note(201, true)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::new(vec![message_id(NOTE)]).unwrap(),
    }));
}

/// `item` plays in `room`, launched by message `note`.
fn plays(rig: &mut Rig, room: u64, item: Item, note: u64) {
    rig.told(started(noted(room, item, note)));
}

fn noted(room: u64, item: Item, note: u64) -> ChannelPlayback {
    let mut playback = current_in(room, item, PlaybackState::Playing, 5);
    playback.current.note = Some(message_id(note));
    playback
}

/// The messages of the thread with the button, and what it is.
fn in_thread(rig: &Rig) -> Vec<(u64, SeeVideoView)> {
    let messages = pins::chat(&rig.harness).messages;
    let shown = messages.iter().filter_map(|message| {
        let video = message.note.as_ref()?.video.clone()?;
        Some((message.id.get(), video))
    });
    shown.collect()
}

fn the_one(rig: &Rig) -> SeeVideoView {
    let mut all = in_thread(rig);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0).1
}

/// In the room, its chat elsewhere, bob's video 7 playing.
fn beside(role: Role) -> Rig {
    let mut rig = Rig::new(role);
    chat_of(&mut rig);
    plays(&mut rig, SALON, item(7, VIDEO, BOB), NOTE);
    rig
}

/// F539: on the message of the video that plays and on it alone, read in the
/// history or just received, and no longer once the video is over.
#[test]
fn the_button_is_on_the_message_of_the_video() {
    let mut rig = Rig::new(Role::Member);
    chat_of(&mut rig);
    assert_eq!(in_thread(&rig), []);
    plays(&mut rig, SALON, item(7, VIDEO, BOB), NOTE);
    let all = in_thread(&rig);
    assert_eq!(all.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [NOTE]);
    assert_eq!(all[0].1.label, "Aller voir la vidéo");
    assert_eq!(all[0].1.state, "En cours dans le salon vocal");
    // The next one has its own, received before or after it plays.
    plays(&mut rig, SALON, item(8, VIDEO, BOB), 204);
    assert_eq!(in_thread(&rig), []);
    let message = note(204, false);
    rig.message(ServerMessage::MessageCreated { message });
    assert_eq!(in_thread(&rig)[0].0, 204);
    rig.told(ended(SALON, VIDEO));
    assert_eq!(in_thread(&rig), []);
}

/// F539: the same among the pinned messages and the results of a search.
#[test]
fn the_button_is_on_the_pinned_and_the_found_message() {
    let mut rig = beside(Role::Member);
    let messages = vec![note(203, false), note(NOTE, false)];
    let expected = [None, Some(the_one(&rig))];
    pins::toggle(&mut rig.harness);
    rig.message(ServerMessage::Pins {
        channel_id: channel(ANNONCES),
        messages: messages.clone(),
        state: HistoryState::Complete,
    });
    let pinned = pins::items(&rig.harness).into_iter();
    assert_eq!(pinned.map(|item| item.video).collect::<Vec<_>>(), expected);
    search::search(&mut rig.harness, "titre");
    rig.message(ServerMessage::SearchResults {
        messages,
        state: HistoryState::Complete,
    });
    let found = search::items(&rig.harness).into_iter();
    assert_eq!(found.map(|item| item.video).collect::<Vec<_>>(), expected);
}

/// F539: the snapshot of a reconnection says which message it is.
#[test]
fn the_button_is_there_after_a_reconnection() {
    let mut rig = Rig::new(Role::Member);
    let mut welcome = welcome("Alpha", Role::Member);
    welcome.server.playbacks = vec![noted(SALON, item(7, VIDEO, BOB), NOTE)];
    let state = ServerState::from_welcome(&welcome);
    rig.harness.states.servers.insert(A, state);
    rig.event(ServerEventKind::Synchronized);
    chat_of(&mut rig);
    assert_eq!(in_thread(&rig)[0].0, NOTE);
}

/// F539: whoever does not see the voice channel has no button: the server tells
/// them nothing of it, and what was known goes with the channel.
#[test]
fn nothing_for_whoever_does_not_see_the_voice_channel() {
    let mut rig = Rig::new(Role::Member);
    chat_of(&mut rig);
    let state = rig.harness.states.servers.get(&A).unwrap();
    let categories = state.categories().to_vec();
    let channels = state.channels().to_vec();
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    plays(&mut rig, JEUX, item(7, VIDEO, BOB), NOTE);
    let button = the_one(&rig);
    rig.message(ServerMessage::LayoutChanged {
        categories,
        channels,
    });
    assert_eq!(in_thread(&rig), []);
    let commands = rig.harness.intent(button.intent);
    assert!(commands.is_empty(), "{commands:?}");
}

/// F539: in the channel, it leads to the call, and launches no player.
#[test]
fn it_leads_to_the_call() {
    let mut rig = beside(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    assert!(call(&rig.harness).is_none());
    let commands = rig.harness.intent(the_one(&rig).intent);
    let joins = |command: &Command| matches!(command, Command::JoinVoice { .. });
    assert!(!commands.iter().any(joins), "already there");
    assert!(call(&rig.harness).is_some_and(|call| call.video.is_some()));
    assert_eq!((rig.host.opened(), rig.status()), (0, None));
}

/// F539, D15: out of it, it joins the channel and shows its call; the video is
/// still not watched.
#[test]
fn out_of_the_channel_it_joins_it() {
    let mut rig = Rig::new(Role::Member);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    chat_of(&mut rig);
    plays(&mut rig, JEUX, item(7, VIDEO, BOB), NOTE);
    let button = the_one(&rig);
    assert_eq!(button.label, "Rejoindre et voir la vidéo");
    assert_eq!(button.state, "En cours dans le salon vocal", "never named");
    let commands = rig.harness.intent(button.intent);
    let joins = |command: &Command| matches!(command, Command::JoinVoice { server: A, channel: room } if *room == channel(JEUX));
    assert!(commands.iter().any(joins), "{commands:?}");
    assert_eq!(cues(&commands).len(), 1, "as from the list of the channels");
    assert!(call(&rig.harness).is_some());
    assert_eq!((rig.host.opened(), rig.status()), (0, None));
}

/// F539: the video ended while the button was clicked: nobody is joined for it.
#[test]
fn a_button_of_a_video_that_is_over_does_nothing() {
    let mut rig = Rig::new(Role::Member);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    chat_of(&mut rig);
    plays(&mut rig, JEUX, item(7, VIDEO, BOB), NOTE);
    let button = the_one(&rig);
    rig.told(ended(JEUX, VIDEO));
    let commands = rig.harness.intent(button.intent);
    assert!(commands.is_empty(), "{commands:?}");
    assert!(call(&rig.harness).is_none());
}

/// F539: watched in a window of its own, or fullscreen, that window comes to
/// the front; the chat stays in the main one.
#[test]
fn it_brings_the_window_of_the_video_to_the_front() {
    for (action, window) in [
        (ViewerMove::OpenWindow, PlayerWindow::Separate),
        (ViewerMove::ToggleFullscreen, PlayerWindow::Fullscreen),
    ] {
        let mut rig = Rig::watching(Role::Member);
        plays(&mut rig, SALON, item(7, VIDEO, BOB), NOTE);
        rig.act(PlaybackIntent::Move(action));
        chat_of(&mut rig);
        let commands = rig.harness.intent(the_one(&rig).intent);
        let front = |command: &Command| matches!(command, Command::Player(PlayerCommand::Front(at)) if *at == window);
        assert!(commands.iter().any(front), "{commands:?}");
        assert!(call(&rig.harness).is_none());
    }
}

/// F539: launched, a video changes nothing of the screen.
#[test]
fn a_launch_does_not_change_the_screen() {
    let mut rig = Rig::new(Role::Member);
    chat_of(&mut rig);
    let shown = |rig: &Rig| (rig.harness.model.current(), rig.harness.model.screen);
    let before = shown(&rig);
    plays(&mut rig, SALON, item(7, VIDEO, ME), NOTE);
    assert_eq!(shown(&rig), before);
    assert!(call(&rig.harness).is_none());
}

/// F563: the one message of a playlist has it as long as one of its videos
/// plays; that of a music never does.
#[test]
fn a_playlist_has_it_for_each_of_its_videos() {
    let mut rig = Rig::new(Role::Member);
    chat_of(&mut rig);
    for id in [7, 8] {
        plays(&mut rig, SALON, item(id, VIDEO, BOB), 201);
        assert_eq!(in_thread(&rig)[0].0, 201, "{id}");
    }
    rig.told(ended(SALON, VIDEO));
    plays(&mut rig, SALON, item(9, PlaybackMedia::Music, BOB), 201);
    assert_eq!(in_thread(&rig), []);
}
