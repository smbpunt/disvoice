//! Bounds of the types added by version 8 (V1.7): each one is tried just
//! inside and just outside, by construction and by deserialization.

use serde_json::json;

use crate::*;

/// Unreadable, or holding something unknown to this version (F622).
fn rejects<T: serde::de::DeserializeOwned + serde::Serialize>(value: serde_json::Value) -> bool {
    !serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

fn link(site: LinkSite, handle: &str) -> ProfileLink {
    ProfileLink {
        site,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

fn span(start: u64, length: u64) -> MentionSpan {
    MentionSpan {
        start: SpanStart::new(start).unwrap(),
        length: SpanLength::new(length).unwrap(),
        user_id: UserId::new(7).unwrap(),
        nickname: Nickname::new("bob").unwrap(),
    }
}

#[test]
fn tagline_bounds() {
    assert!(Tagline::new("é".repeat(MAX_TAGLINE_CHARS)).is_ok());
    assert!(Tagline::new("é".repeat(MAX_TAGLINE_CHARS + 1)).is_err());
    assert!(Tagline::new("").is_err());
    assert_eq!(
        Tagline::new("deux\nlignes"),
        Err(ValidationError::ControlCharacter { field: "tagline" })
    );
    assert_eq!(
        Tagline::new("   "),
        Err(ValidationError::Untrimmed { field: "tagline" })
    );
    assert!(Tagline::new(" bord").is_err());
    assert!(Tagline::new("Joueur de *Doom* depuis 1993").is_ok());
    assert!(rejects::<Tagline>(json!("x".repeat(101))));
    assert!(rejects::<Tagline>(json!("a\tb")));
    assert!(serde_json::from_value::<Tagline>(json!("x".repeat(100))).is_ok());
}

/// One line of plain text: neither line separator nor bidirectional
/// control, the characters just around them are kept.
#[test]
fn tagline_refuses_separators_and_bidi_controls() {
    for refused in [
        '\u{2028}', '\u{2029}', '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}',
    ] {
        assert_eq!(
            Tagline::new(format!("a{refused}b")),
            Err(ValidationError::ForbiddenCharacter { field: "tagline" }),
            "{refused:?}"
        );
        assert!(rejects::<Tagline>(json!(format!("a{refused}b"))));
    }
    for kept in ['\u{2027}', '\u{202F}', '\u{2065}', '\u{206A}'] {
        assert!(Tagline::new(format!("a{kept}b")).is_ok(), "{kept:?}");
    }
}

#[test]
fn link_handle_bounds() {
    assert!(LinkHandle::new("a".repeat(MAX_LINK_HANDLE_CHARS)).is_ok());
    assert!(LinkHandle::new("a".repeat(MAX_LINK_HANDLE_CHARS + 1)).is_err());
    assert!(LinkHandle::new("").is_err());
    for valid in ["a", "Alice_99", "alice.tv", "a-b.c_d", "0"] {
        assert!(LinkHandle::new(valid).is_ok(), "{valid}");
    }
    for forbidden in [".alice", "alice.", ".", "a/b", "a b", "a@b", "é", "a?x=1"] {
        assert_eq!(
            LinkHandle::new(forbidden),
            Err(ValidationError::ForbiddenCharacter { field: "handle" }),
            "{forbidden}"
        );
    }
    assert!(rejects::<LinkHandle>(json!("https://github.com/a")));
    assert!(rejects::<LinkHandle>(json!("x".repeat(65))));
}

#[test]
fn link_sites_are_the_listed_ones() {
    let sites = [
        (LinkSite::Github, "github"),
        (LinkSite::Gitlab, "gitlab"),
        (LinkSite::Twitch, "twitch"),
        (LinkSite::Youtube, "youtube"),
        (LinkSite::X, "x"),
        (LinkSite::Bluesky, "bluesky"),
        (LinkSite::Instagram, "instagram"),
        (LinkSite::Tiktok, "tiktok"),
        (LinkSite::Steam, "steam"),
        (LinkSite::Reddit, "reddit"),
        (LinkSite::Linkedin, "linkedin"),
    ];
    for (site, text) in sites {
        assert_eq!(serde_json::to_value(site).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<LinkSite>(json!(text)).unwrap(),
            site
        );
    }
    assert!(rejects::<LinkSite>(json!("mastodon")));
    assert!(rejects::<LinkSite>(json!("GitHub")));
}

#[test]
fn profile_links_bounds() {
    let five: Vec<ProfileLink> = (1..=MAX_PROFILE_LINKS)
        .map(|n| link(LinkSite::Github, &format!("u{n}")))
        .collect();
    assert!(ProfileLinks::new(five.clone()).is_ok());
    let mut six = five;
    six.push(link(LinkSite::Github, "u6"));
    assert!(ProfileLinks::new(six).is_err());
    let twice = vec![link(LinkSite::X, "a"), link(LinkSite::X, "a")];
    assert_eq!(
        ProfileLinks::new(twice),
        Err(ValidationError::Duplicate { field: "links" })
    );
    let cased = vec![
        link(LinkSite::Github, "Alice"),
        link(LinkSite::Github, "alice"),
    ];
    assert_eq!(
        ProfileLinks::new(cased),
        Err(ValidationError::Duplicate { field: "links" }),
        "case ignored"
    );
    let sites = vec![link(LinkSite::X, "a"), link(LinkSite::Steam, "a")];
    let kept = ProfileLinks::new(sites.clone()).unwrap();
    assert_eq!(kept.as_slice(), sites, "order chosen by the member");
}

#[test]
fn avatar_bounds() {
    assert!(AvatarId::new("a".repeat(MAX_AVATAR_ID_CHARS)).is_ok());
    assert!(AvatarId::new("a".repeat(MAX_AVATAR_ID_CHARS + 1)).is_err());
    assert!(AvatarId::new("").is_err());
    assert!(AvatarId::new("a/b").is_err());
    assert!(AvatarId::new("a.b").is_err());
    assert!(AvatarSize::new(1).is_ok());
    assert!(AvatarSize::new(MAX_AVATAR_BYTES).is_ok());
    assert!(AvatarSize::new(MAX_AVATAR_BYTES + 1).is_err());
    assert!(AvatarSize::new(0).is_err());
    assert!(AvatarPixels::new(MAX_AVATAR_PIXELS).is_ok());
    assert!(AvatarPixels::new(MAX_AVATAR_PIXELS + 1).is_err());
    assert!(AvatarPixels::new(0).is_err());
    assert!(AvatarFormat::try_from(ImageFormat::Gif).is_err());
    assert_eq!(ImageFormat::from(AvatarFormat::Jpeg), ImageFormat::Jpeg);
}

#[test]
fn member_count_bounds() {
    assert!(MemberCount::new(0).is_ok());
    assert!(MemberCount::new(u64::from(u32::MAX)).is_ok());
    assert!(MemberCount::new(u64::from(u32::MAX) + 1).is_err());
}

#[test]
fn enumerations_shapes() {
    let features = ProfileFeatures::default();
    assert_eq!(
        serde_json::to_value(features).unwrap(),
        json!({"photos": "enabled", "links": "enabled", "taglines": "enabled"})
    );
    assert!(rejects::<Status>(json!("busy")));
    assert!(rejects::<FeatureState>(json!(true)));
    assert!(rejects::<ProfileModeration>(json!("kicked")));
}

#[test]
fn span_bounds() {
    assert!(SpanLength::new(1).is_err());
    assert!(SpanLength::new(2).is_ok());
    assert!(SpanLength::new(MAX_MESSAGE_CHARS as u64).is_ok());
    assert!(SpanLength::new(MAX_MESSAGE_CHARS as u64 + 1).is_err());
    assert!(SpanStart::new(MAX_MESSAGE_CHARS as u64 - 2).is_ok());
    assert!(SpanStart::new(MAX_MESSAGE_CHARS as u64 - 1).is_err());
    let hundred: Vec<MentionSpan> = (0..MAX_MENTION_SPANS as u64)
        .map(|n| span(n * 2, 2))
        .collect();
    assert!(MentionSpans::new(hundred.clone()).is_ok());
    let mut too_many = hundred;
    too_many.push(span(MAX_MENTION_SPANS as u64 * 2, 2));
    assert!(MentionSpans::new(too_many).is_err());
}

#[test]
fn spans_are_sorted_and_apart() {
    assert!(MentionSpans::new(vec![span(0, 4), span(4, 4)]).is_ok());
    let overlap = MentionSpans::new(vec![span(0, 4), span(3, 4)]);
    assert_eq!(
        overlap,
        Err(ValidationError::Inconsistent {
            field: "mention_spans"
        })
    );
    assert!(MentionSpans::new(vec![span(4, 4), span(0, 4)]).is_err());
    assert!(MentionSpans::new(vec![span(0, 4), span(0, 4)]).is_err());
    assert!(MentionSpans::new(vec![span(0, 10), span(2, 2)]).is_err());
    let json = json!([{"start": 4, "length": 2, "user_id": 1, "nickname": "ab"},
                      {"start": 0, "length": 2, "user_id": 1, "nickname": "ab"}]);
    assert!(rejects::<MentionSpans>(json));
}

#[test]
fn spans_fit_in_the_text() {
    let body = MessageBody::new("@bob").unwrap();
    let spans = |list| MentionSpans::new(list).unwrap();
    let text = TextContent::text(body.clone());
    assert!(
        text.clone()
            .with_mention_spans(spans(vec![span(0, 4)]))
            .is_ok()
    );
    assert!(
        text.clone()
            .with_mention_spans(spans(vec![span(1, 4)]))
            .is_err()
    );
    assert!(text.with_mention_spans(spans(vec![span(3, 2)])).is_err());
    let quote = QuotedText::text(body);
    assert!(
        quote
            .clone()
            .with_mention_spans(spans(vec![span(0, 4)]))
            .is_ok()
    );
    assert!(quote.with_mention_spans(spans(vec![span(0, 5)])).is_err());
    let file = Attachment {
        id: FileId::new(1).unwrap(),
        name: FileName::new("a.bin").unwrap(),
        size: FileSize::new(1).unwrap(),
        kind: FileKind::File,
    };
    let files_only = TextContent::new(None, vec![file]).unwrap();
    assert!(
        files_only
            .clone()
            .with_mention_spans(MentionSpans::default())
            .is_ok()
    );
    assert!(
        files_only
            .with_mention_spans(spans(vec![span(0, 2)]))
            .is_err()
    );
    let quote_of_file = QuotedText::new(None, Some(FileName::new("a").unwrap())).unwrap();
    assert!(
        quote_of_file
            .with_mention_spans(spans(vec![span(0, 2)]))
            .is_err()
    );
}

/// A reply quotes the spans of the message it quotes.
#[test]
fn quote_keeps_the_spans() {
    let content = TextContent::text(MessageBody::new("@bob !").unwrap())
        .with_mention_spans(MentionSpans::new(vec![span(0, 4)]).unwrap())
        .unwrap();
    let quote = QuotedContent::of(&content.clone().into());
    assert_eq!(
        quote.as_text().unwrap().mention_spans(),
        content.mention_spans()
    );
}
