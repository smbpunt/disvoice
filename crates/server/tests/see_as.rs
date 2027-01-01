//! « See as » (F610) against a real server: what is explained of someone is
//! what their requests get, for the actions that the lists already decide.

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
    ErrorCode, ExplainedActions, FileName, FileSize, HistoryAnchor, MentionSet, PlaybackAction,
    PlaybackEntryId, RoleIds, ServerMessage, SettingsEvent, SettingsRequest, SettingsScope,
    ShareAudio, ShareEnd, ShareSource, UploadContent, UploadSpec, UserId, VideoRequest,
};
use files_common::Session;
use play_common::{Bench, Refused, at, control, join};
use playback_common::{OFF, switch};

use ChannelAction::{Control, Launch, MentionEveryone, SendFiles, Share, View, Webcam};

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

/// Accepted, or refused for want of this right?
fn allowed(answer: Result<(), ErrorCode>, refusal: &ErrorCode) -> bool {
    assert!(
        answer.is_ok() || answer.as_ref() == Err(refusal),
        "{answer:?}"
    );
    answer.is_ok()
}

/// Does `session` do this, asked for real in `text` or in the voice channel
/// where they are, with what someone else plays there?
async fn does(
    bench: &Bench,
    session: &mut Session,
    (text, playing): (ChannelId, PlaybackEntryId),
    action: ChannelAction,
) -> bool {
    let forbidden = ErrorCode::Forbidden;
    match action {
        View => {
            let anchor = HistoryAnchor::Latest;
            let channel_id = text;
            let read = ClientMessage::FetchHistory { channel_id, anchor };
            allowed(session.ask(read).await.0, &ErrorCode::NotFound)
        }
        SendFiles => {
            let file = UploadSpec {
                name: FileName::new("a.txt").unwrap(),
                size: FileSize::new(4).unwrap(),
                content: UploadContent::File,
            };
            let begun = session.begin(text, file).await.map(|_| ());
            allowed(begun, &ErrorCode::FilesNotAllowed)
        }
        MentionEveryone => {
            let sent = session.send(text, Some("@tous ici"), &[]).await;
            sent.unwrap().mentions == MentionSet::Everyone
        }
        Share => {
            let start = ClientMessage::StartShare {
                source: ShareSource::Screen,
                audio: ShareAudio::Silent,
            };
            let started = allowed(session.ask(start).await.0, &forbidden);
            if started {
                let user_id = session.user_id;
                let stop = ClientMessage::StopShare {
                    user_id,
                    reason: ShareEnd::Requested,
                };
                session.ask(stop).await.0.unwrap();
            }
            started
        }
        Webcam => {
            let start = ClientMessage::Video(VideoRequest::StartWebcam);
            let started = allowed(session.ask(start).await.0, &forbidden);
            if started {
                let user_id = session.user_id;
                let stop = VideoRequest::StopWebcam { user_id };
                session.ask(ClientMessage::Video(stop)).await.0.unwrap();
            }
            started
        }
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
            allowed(control(session, playing, seek).await, &forbidden)
        }
        ChannelAction::Write | ChannelAction::React | ChannelAction::Speak => {
            panic!("{action:?} is not applied yet")
        }
    }
}

/// F610: each list, in turn for nobody, the members and everyone; a visitor, a
/// member and an admin; what is explained of them, or of their role alone, is
/// what they get.
#[tokio::test]
async fn what_is_explained_is_what_requests_get() {
    let mut bench = Bench::start().await;
    let (text, salon) = (bench.channel("général"), bench.channel("salon"));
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
    let entry = bench.play(&mut host, salon, ("la sienne", 600)).await;
    let mut subjects = [(visitor, VISITOR), (member_of, MEMBER), (admin, ADMIN)];
    let actions = [
        (text, SendFiles),
        (text, MentionEveryone),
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
                let done = does(&bench, session, (text, entry), action).await;
                assert_eq!(done, expected, "{action:?} for {whom:?}, {own}");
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
