//! « See as » (F610) against a real server: what is explained of someone is
//! what their requests get, for the ten actions of the lists.

mod common;
mod files_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use common::roles::{ADMIN, EVERYONE, MEMBER, VISITOR, grant, role_id};
use common::settings::{Whom, allow, set_in};
use disvoice_protocol::{
    AccessAnswer, AccessGrant, AccessLack, AccessSubject, ChannelAction, ChannelId, ClientMessage,
    Emoji, ErrorCode, ExplainedActions, FileName, FileRequest, FileSize, HistoryAnchor, MentionSet,
    MessageId, PlaybackAction, PlaybackEntryId, RoleIds, ServerMessage, SettingsEvent,
    SettingsRequest, SettingsScope, ShareAudio, ShareEnd, ShareSource, SpeakingState,
    UploadContent, UploadSpec, UserId, VideoRequest,
};
use files_common::Session;
use play_common::{Bench, Refused, at, control, join};
use playback_common::{OFF, switch};

use ChannelAction::{
    Control, Launch, MentionEveryone, React, SendFiles, Share, Speak, View, Webcam, Write,
};

fn explain(channel_id: ChannelId, subject: AccessSubject) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::ExplainAccess {
        channel_id,
        subject,
    })
}

async fn explained(
    admin: &mut Session,
    channel: ChannelId,
    subject: AccessSubject,
) -> ExplainedActions {
    let (answer, mut told) = admin.ask(explain(channel, subject)).await;
    assert_eq!(answer, Ok(()));
    let is_answer = |m: &ServerMessage| {
        matches!(
            m,
            ServerMessage::Settings(SettingsEvent::AccessExplained { .. })
        )
    };
    let found = match told.iter().position(is_answer) {
        Some(rank) => told.remove(rank),
        None => admin.wait_for(is_answer).await,
    };
    match found {
        ServerMessage::Settings(SettingsEvent::AccessExplained {
            channel_id,
            subject: about,
            actions,
        }) => {
            assert_eq!((channel_id, about), (channel, subject));
            actions
        }
        other => unreachable!("{other:?}"),
    }
}

fn answer(actions: &ExplainedActions, action: ChannelAction) -> AccessAnswer {
    let mut all = actions.as_slice().iter();
    let found = all.find(|explained| explained.action == action);
    found.unwrap().answer.clone()
}

fn is_yes(actions: &ExplainedActions, action: ChannelAction) -> bool {
    matches!(answer(actions, action), AccessAnswer::Yes(_))
}

fn member(user_id: UserId) -> AccessSubject {
    AccessSubject::Member { user_id }
}

fn role(role: u64) -> AccessSubject {
    AccessSubject::Role {
        role_id: role_id(role),
    }
}

/// Accepted, or refused for want of a right: this refusal, or that of a channel
/// that one does not see?
fn allowed(answer: Result<(), ErrorCode>, refusal: &ErrorCode) -> bool {
    let refused = [Err(refusal), Err(&ErrorCode::NotFound)];
    let known = answer.is_ok() || refused.contains(&answer.as_ref());
    assert!(known, "{answer:?}");
    answer.is_ok()
}

/// Where everything is asked for.
#[derive(Clone, Copy)]
struct Place {
    text: ChannelId,
    /// Of someone else, in `text`.
    message: MessageId,
    /// Launched by someone else, in the voice channel where everyone is.
    playing: PlaybackEntryId,
}

/// Does `session` send a file there? Without writing, that is what is refused.
async fn sends_a_file(session: &mut Session, text: ChannelId) -> bool {
    let file = UploadSpec {
        name: FileName::new("a.txt").unwrap(),
        size: FileSize::new(4).unwrap(),
        content: UploadContent::File,
    };
    match session.begin(text, file).await {
        Ok(upload_id) => {
            let cancel = FileRequest::CancelUpload { upload_id };
            session.ask(ClientMessage::Files(cancel)).await.0.unwrap();
            true
        }
        Err(ErrorCode::Forbidden) => false,
        Err(refused) => allowed(Err(refused), &ErrorCode::FilesNotAllowed),
    }
}

/// Does `session` do this in voice? Once done, `undo` takes it back.
async fn in_voice(session: &mut Session, request: ClientMessage, undo: ClientMessage) -> bool {
    let done = allowed(session.ask(request).await.0, &ErrorCode::Forbidden);
    if done {
        session.ask(undo).await.0.unwrap();
    }
    done
}

async fn speaks(session: &mut Session) -> bool {
    let speak = |state| ClientMessage::SetSpeaking { state };
    let silent = speak(SpeakingState::Silent);
    in_voice(session, speak(SpeakingState::Speaking), silent).await
}

async fn shares(session: &mut Session) -> bool {
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    };
    let stop = ClientMessage::StopShare {
        user_id: session.user_id,
        reason: ShareEnd::Requested,
    };
    in_voice(session, start, stop).await
}

async fn shows_a_webcam(session: &mut Session) -> bool {
    let user_id = session.user_id;
    let stop = ClientMessage::Video(VideoRequest::StopWebcam { user_id });
    in_voice(
        session,
        ClientMessage::Video(VideoRequest::StartWebcam),
        stop,
    )
    .await
}

/// Does `session` do this, asked for real?
async fn does(bench: &Bench, session: &mut Session, place: Place, action: ChannelAction) -> bool {
    let forbidden = ErrorCode::Forbidden;
    let channel_id = place.text;
    match action {
        View => {
            let anchor = HistoryAnchor::Latest;
            let read = ClientMessage::FetchHistory { channel_id, anchor };
            allowed(session.ask(read).await.0, &ErrorCode::NotFound)
        }
        Write => {
            let sent = session.send(channel_id, Some("bonjour"), &[]).await;
            allowed(sent.map(|_| ()), &forbidden)
        }
        React => {
            let (message_id, emoji) = (place.message, Emoji::new("👍").unwrap());
            let add = ClientMessage::AddReaction { message_id, emoji };
            allowed(session.ask(add).await.0, &forbidden)
        }
        SendFiles => sends_a_file(session, channel_id).await,
        MentionEveryone => match session.send(channel_id, Some("@tous ici"), &[]).await {
            Ok(sent) => sent.mentions == MentionSet::Everyone,
            Err(refused) => allowed(Err(refused), &forbidden),
        },
        Speak => speaks(session).await,
        Share => shares(session).await,
        Webcam => shows_a_webcam(session).await,
        Launch => match bench.launch(session, "la leur").await {
            Ok(_) => true,
            Err(refused) => {
                assert_eq!(refused, Refused::Error(forbidden));
                false
            }
        },
        Control => {
            let position_ms = at(5);
            let seek = PlaybackAction::Seek { position_ms };
            allowed(control(session, place.playing, seek).await, &forbidden)
        }
    }
}

/// A visitor, a member and an admin, with their role; where they are asked,
/// among what someone else wrote in `text` and launched in `salon`; and this
/// person, who stays there.
async fn people(
    bench: &mut Bench,
    (text, salon): (ChannelId, ChannelId),
) -> ([(Session, u64); 3], Place, Session) {
    let mut host = bench.seated("hôte", salon).await;
    let visitor = bench.seated("visiteur", salon).await;
    let member_of = bench.seated("membre", salon).await;
    let admin = bench.seated("admin", salon).await;
    for (user, role) in [
        (host.user_id, ADMIN),
        (member_of.user_id, MEMBER),
        (admin.user_id, ADMIN),
    ] {
        bench.root.ask(grant(user, role)).await.0.unwrap();
    }
    let playing = bench.play(&mut host, salon, ("la sienne", 600)).await;
    let message = host.send(text, Some("la sienne"), &[]).await.unwrap().id;
    let place = Place {
        text,
        message,
        playing,
    };
    let people = [(visitor, VISITOR), (member_of, MEMBER), (admin, ADMIN)];
    (people, place, host)
}

/// F610: each list, in turn for nobody, the members and everyone; a visitor, a
/// member and an admin; what is explained of them, or of their role alone, is
/// what they get. Where nobody is named, so is all the rest of the channel.
#[tokio::test]
async fn what_is_explained_is_what_requests_get() {
    let mut bench = Bench::start().await;
    let (text, salon) = (bench.channel("général"), bench.channel("salon"));
    let (mut subjects, place, _host) = people(&mut bench, (text, salon)).await;
    let actions = [
        (text, MentionEveryone),
        (text, SendFiles),
        (text, Write),
        (text, React),
        (salon, Speak),
        (salon, Share),
        (salon, Webcam),
        (salon, Launch),
        (salon, Control),
        // Last: closed, the rest of the channel is as well.
        (text, View),
    ];
    for (channel, action) in actions {
        for (names, whom) in [Whom::Admins, Whom::Members, Whom::Everyone]
            .into_iter()
            .enumerate()
        {
            let list = set_in(channel, allow(action, whom));
            bench.root.ask(list).await.0.unwrap();
            for (rank, (session, own)) in subjects.iter_mut().enumerate() {
                let about = explained(&mut bench.root, channel, member(session.user_id)).await;
                let alone = explained(&mut bench.root, channel, role(*own)).await;
                assert_eq!(about, alone, "{action:?} for {whom:?}, {own}");
                let expected = rank + names >= 2;
                assert_eq!(is_yes(&about, action), expected, "{action:?}, {own}");
                let done = does(&bench, session, place, action).await;
                assert_eq!(done, expected, "{action:?} for {whom:?}, {own}");
                if whom != Whom::Admins {
                    continue;
                }
                let here = actions.iter().filter(|(place, _)| *place == channel);
                for (_, other) in here {
                    let done = does(&bench, session, place, *other).await;
                    let said = is_yes(&about, *other);
                    assert_eq!(done, said, "{other:?} without {action:?}, {own}");
                }
            }
        }
    }
    bench.server.shutdown().await;
}

/// F610, F542: switched off, nobody launches nor controls, admins included.
#[tokio::test]
async fn the_switch_of_the_server_is_explained() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut admin = bench.seated("admin", salon).await;
    let give = grant(admin.user_id, ADMIN);
    bench.root.ask(give).await.0.unwrap();
    bench.launch(&mut admin, "avant").await.unwrap();
    switch(&mut bench.root, OFF).await.unwrap();
    let about = explained(&mut bench.root, salon, member(admin.user_id)).await;
    for action in [Launch, Control] {
        let off = AccessAnswer::No(AccessLack::SwitchedOff);
        assert_eq!(answer(&about, action), off);
    }
    let refused = bench.launch(&mut admin, "après").await;
    assert_eq!(refused, Err(Refused::Error(ErrorCode::InvalidState)));
    bench.server.shutdown().await;
}

/// F610, F110: a member who does not see a channel is told so for each action;
/// moved there, they are in it for that reason, as long as they stay.
#[tokio::test]
async fn a_guest_is_explained_where_they_were_moved() {
    let mut bench = Bench::start().await;
    let (salon, backstage) = (bench.channel("salon"), bench.channel("coulisses"));
    let mut alice = bench.seated("alice", salon).await;
    let about = member(alice.user_id);
    let from = SettingsScope::Channel {
        channel_id: backstage,
    };
    let roles = RoleIds::default();
    let hidden = AccessAnswer::No(AccessLack::Hidden { roles, from });
    let before = explained(&mut bench.root, backstage, about).await;
    assert_eq!(answer(&before, ChannelAction::Speak), hidden);
    assert_eq!(answer(&before, Share), hidden);
    let entered = join(&mut alice, backstage).await;
    assert_eq!(entered, Err(ErrorCode::NotFound));

    let order = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: backstage,
    };
    bench.root.ask(order).await.0.unwrap();
    let moved = explained(&mut bench.root, backstage, about).await;
    let speaks = answer(&moved, ChannelAction::Speak);
    assert_eq!(speaks, AccessAnswer::Yes(AccessGrant::Moved));
    let (role_id, from) = (role_id(EVERYONE), SettingsScope::Server);
    let shares = AccessAnswer::Yes(AccessGrant::Role { role_id, from });
    assert_eq!(answer(&moved, Share), shares);
    assert_eq!(answer(&moved, ChannelAction::Write), hidden);
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    };
    alice.ask(start).await.0.unwrap();
    join(&mut alice, salon).await.unwrap();
    let after = explained(&mut bench.root, backstage, about).await;
    assert_eq!(after, before);
    bench.server.shutdown().await;
}

/// For the admins alone, whatever they ask about; a channel, a role or a member
/// that does not exist is said.
#[tokio::test]
async fn only_an_admin_sees_as_someone() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.member("alice").await;
    let nowhere = ChannelId::new(999).unwrap();
    let nobody = member(UserId::new(999).unwrap());
    for request in [
        explain(salon, member(alice.user_id)),
        explain(nowhere, role(MEMBER)),
        explain(salon, role(99)),
    ] {
        let refused = alice.ask(request).await.0;
        assert_eq!(refused, Err(ErrorCode::Forbidden));
    }
    for request in [
        explain(nowhere, role(MEMBER)),
        explain(salon, role(99)),
        explain(salon, nobody),
    ] {
        let refused = bench.root.ask(request).await.0;
        assert_eq!(refused, Err(ErrorCode::NotFound));
    }
    bench.server.shutdown().await;
}
