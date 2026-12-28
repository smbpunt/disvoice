//! Messages that existed before version 14 and that it changes.

use super::*;
use crate::messages::tests::server_messages::all_server_messages;
use crate::types::tests_v14::{VIDEO, accepts, current, current_json, title, video};

fn note() -> PlaybackNote {
    PlaybackNote::Entry(EntryNote {
        media: PlaybackMedia::Video,
        video_id: video(VIDEO),
        title: title("Un titre"),
        outcome: PlaybackOutcome::Launched,
    })
}

/// F539: a note is a message like any other, with an author, a date and
/// reactions, but without text nor file; one can reply to it.
#[test]
fn a_note_travels_as_a_message() {
    let created = all_server_messages()
        .into_iter()
        .find(|message| matches!(message, ServerMessage::MessageCreated { .. }))
        .unwrap();
    let ServerMessage::MessageCreated { message: created } = created else {
        unreachable!()
    };
    let message = ChatMessage {
        content: MessageContent::Playback(note()),
        reply: Some(Reply::Available {
            message_id: MessageId::new(4).unwrap(),
            author_id: UserId::new(3).unwrap(),
            author_nickname: Nickname::new("bob").unwrap(),
            content: QuotedContent::Playback(note()),
        }),
        ..created
    };
    let sent = ServerMessage::MessageCreated { message };
    let frame = serde_json::to_value(&sent).unwrap();
    let written = &frame["message"];
    assert_eq!(written["kind"], "playback");
    assert_eq!(written["media"], "video");
    assert_eq!(written["video_id"], VIDEO);
    assert_eq!(written["title"], "Un titre");
    assert_eq!(written["outcome"], "launched");
    assert_eq!(written["reply"]["kind"], "playback");
    assert_eq!(written["reply"]["outcome"], "launched");
    for of_a_text in ["body", "attachments", "mention_spans"] {
        assert!(written.get(of_a_text).is_none(), "{of_a_text}");
    }
    assert_eq!(read_server(frame.clone()).unwrap(), sent);
    let mut without_kind = frame.clone();
    without_kind["message"] = without(written, "kind");
    assert!(read_server(without_kind).is_err());
}

/// F544: a track of the `voice` session is that of a member or the music.
#[test]
fn a_track_says_whose_sound_it_is() {
    let mid = MediaId::new("3").unwrap();
    let member = json!({"type": "voice_track", "source": "member", "user_id": 5, "mid": "3"});
    let music = json!({"type": "voice_track", "source": "music", "mid": "3"});
    let source = TrackSource::Member {
        user_id: UserId::new(5).unwrap(),
    };
    let track = |source| ServerMessage::VoiceTrack {
        source,
        mid: mid.clone(),
    };
    assert_json(track(source), member.clone());
    assert_json(track(TrackSource::Music), music.clone());
    for wrong in [
        without(&member, "source"),
        without(&member, "user_id"),
        without(&member, "mid"),
        without(&music, "mid"),
        json!({"type": "voice_track", "source": "bot", "user_id": 5, "mid": "3"}),
    ] {
        assert!(read_server(wrong.clone()).is_err(), "{wrong}");
    }
}

/// F541: the right to launch, apart from the one to share.
#[test]
fn a_voice_channel_says_who_launches() {
    let kind = ChannelKind::Voice {
        bitrate: Bitrate::DEFAULT,
        share: SharePolicy::Everyone,
        webcam: SharePolicy::Everyone,
        playback: PlaybackPolicy::Admins,
    };
    let frame = json!({"type": "voice", "bitrate": 64, "share": "everyone",
                       "webcam": "everyone", "playback": "admins"});
    assert_json(kind, frame.clone());
    assert!(!accepts::<ChannelKind>(without(&frame, "playback")));
}

/// F542: without a word from the server, music is not there.
#[test]
fn the_functions_say_music_and_videos() {
    let features = ServerFeatures::default();
    assert_eq!(features.playback, FeatureState::Enabled);
    assert_eq!(features.music, FeatureState::Disabled);
    let frame = serde_json::to_value(features).unwrap();
    assert_eq!(frame["playback"], "enabled");
    assert_eq!(frame["music"], "disabled");
    for field in ["playback", "music"] {
        assert!(!accepts::<ServerFeatures>(without(&frame, field)));
    }
}

/// F543: whoever connects learns what each channel plays.
#[test]
fn the_snapshot_says_what_plays() {
    let refreshed = all_server_messages()
        .into_iter()
        .find(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .unwrap();
    let ServerMessage::ViewRefreshed { mut server } = refreshed else {
        unreachable!()
    };
    server.playbacks = vec![ChannelPlayback {
        channel_id: channel(2),
        media: PlaybackMedia::Video,
        current: current(),
    }];
    let frame = serde_json::to_value(ServerMessage::ViewRefreshed {
        server: server.clone(),
    })
    .unwrap();
    let written = json!([{"channel_id": 2, "media": "video", "current": current_json()}]);
    assert_eq!(frame["server"]["playbacks"], written);
    let read = read_server(frame.clone()).unwrap();
    assert_eq!(read, ServerMessage::ViewRefreshed { server });
    let mut absent = frame.clone();
    absent["server"] = without(&frame["server"], "playbacks");
    assert!(read_server(absent).is_err());
}
