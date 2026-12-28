//! F539: the message of an entry, next to the texts that people write.

use super::*;

fn note() -> PlaybackNote {
    PlaybackNote::Entry(EntryNote {
        media: PlaybackMedia::Music,
        video_id: video(VIDEO),
        title: title("Un titre"),
        outcome: PlaybackOutcome::Launched,
    })
}

fn note_json() -> Value {
    json!({"media": "music", "video_id": VIDEO, "title": "Un titre", "outcome": "launched"})
}

/// `frame` with this `kind`.
fn tagged(mut frame: Value, kind: &str) -> Value {
    frame["kind"] = json!(kind);
    frame
}

#[test]
fn a_note_has_this_shape() {
    assert_json(note(), note_json());
    for field in note_json().as_object().unwrap().keys() {
        let absent = without(&note_json(), field);
        assert!(!accepts::<PlaybackNote>(absent), "{field}");
    }
    for (outcome, name) in [
        (PlaybackOutcome::Launched, "launched"),
        (PlaybackOutcome::Blocked, "blocked"),
        (PlaybackOutcome::Live, "live"),
        (PlaybackOutcome::Failed, "failed"),
    ] {
        assert_json(outcome, json!(name));
    }
    assert!(!accepts::<PlaybackOutcome>(json!("skipped")));
}

/// The kind is always written: a message is never taken for the other.
#[test]
fn a_message_is_a_text_or_a_note() {
    let text = json!({"body": "bonjour", "attachments": [], "mention_spans": []});
    let body = MessageBody::new("bonjour").unwrap();
    assert_json(
        MessageContent::text(body.clone()),
        tagged(text.clone(), "text"),
    );
    assert_json(
        MessageContent::Playback(note()),
        tagged(note_json(), "playback"),
    );
    assert!(!accepts::<MessageContent>(text.clone()), "no kind");
    assert!(!accepts::<MessageContent>(note_json()), "no kind");
    for (frame, kind) in [
        (text, "playback"),
        (note_json(), "text"),
        (note_json(), "music"),
        // The rules of a text still apply: neither text nor file.
        (
            json!({"body": null, "attachments": [], "mention_spans": []}),
            "text",
        ),
    ] {
        let frame = tagged(frame, kind);
        assert!(!accepts::<MessageContent>(frame.clone()), "{frame}");
    }
}

#[test]
fn a_quote_is_a_text_or_a_note() {
    let text = json!({"body": "bonjour", "attachment": null, "mention_spans": []});
    let body = MessageBody::new("bonjour").unwrap();
    assert_json(QuotedContent::text(body), tagged(text.clone(), "text"));
    assert_json(
        QuotedContent::Playback(note()),
        tagged(note_json(), "playback"),
    );
    assert!(!accepts::<QuotedContent>(text), "no kind");
    let empty = json!({"body": null, "attachment": null, "mention_spans": []});
    assert!(!accepts::<QuotedContent>(tagged(empty, "text")));
}

/// A reply to a note quotes all of it; a note has neither text nor file.
#[test]
fn a_note_is_quoted_whole() {
    let content = MessageContent::Playback(note());
    assert_eq!(content.as_text(), None);
    assert_eq!(content.attachments(), []);
    let quote = QuotedContent::of(&content);
    assert_eq!(quote, QuotedContent::Playback(note()));
    assert_eq!(quote.as_text(), None);
}
