//! Bounds of the types added by version 10 (V1.9, link previews): each one
//! is tried just inside and just outside, by construction and by
//! deserialization (F415 to F418, F398).

use serde_json::{Value, json};

use crate::*;

mod preview;

fn rejects<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    !accepts::<T>(value)
}

/// Read, and holding nothing unknown to this version (F622).
fn accepts<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

#[test]
fn preview_text_lengths() {
    assert!(PreviewTitle::new("é".repeat(150)).is_ok());
    assert_eq!(
        PreviewTitle::new("é".repeat(151)),
        Err(ValidationError::TooLong {
            field: "title",
            max: 150,
            actual: 151
        })
    );
    assert!(PreviewDescription::new("x".repeat(300)).is_ok());
    assert!(PreviewDescription::new("x".repeat(301)).is_err());
    assert!(PreviewLabel::new("x".repeat(64)).is_ok());
    assert!(PreviewLabel::new("x".repeat(65)).is_err());
    assert!(PreviewTitle::new("…").is_ok());
    assert_eq!(
        PreviewTitle::new(""),
        Err(ValidationError::TooShort {
            field: "title",
            min: 1,
            actual: 0
        })
    );
    assert!(accepts::<PreviewDescription>(json!("x".repeat(300))));
    assert!(rejects::<PreviewDescription>(json!("x".repeat(301))));
    assert!(rejects::<PreviewLabel>(json!("x".repeat(65))));
    assert!(rejects::<PreviewTitle>(json!("")));
}

#[test]
fn preview_text_refuses_control_and_format_characters() {
    let refused = [
        '\u{0}',
        '\n',
        '\r',
        '\t',
        '\u{7f}',
        '\u{85}', // controls (Cc)
        '\u{200b}',
        '\u{200c}',
        '\u{200d}',
        '\u{200e}',
        '\u{200f}', // invisible, marks
        '\u{202a}',
        '\u{202b}',
        '\u{202c}',
        '\u{202d}',
        '\u{202e}', // embeddings
        '\u{2066}',
        '\u{2067}',
        '\u{2068}',
        '\u{2069}',
        '\u{061c}', // isolates, ALM
        '\u{2060}',
        '\u{feff}',
        '\u{00ad}', // word joiner, BOM, soft hyphen
        '\u{e0000}',
        '\u{e0001}',
        '\u{e0041}',
        '\u{e007f}', // tags
        '\u{2028}',
        '\u{2029}', // separators
        '\u{a0}',
        '\u{2003}',
        '\u{3000}', // blanks other than U+0020
    ];
    for c in refused {
        let text = format!("a{c}b");
        assert!(PreviewTitle::new(text.clone()).is_err(), "{c:?}");
        assert!(rejects::<PreviewTitle>(json!(text)), "{c:?}");
        assert!(rejects::<PreviewLabel>(json!(format!("a{c}b"))), "{c:?}");
        assert!(is_refused_in_preview(c), "{c:?}");
    }
    assert_eq!(
        PreviewTitle::new("a\u{202e}b"),
        Err(ValidationError::ForbiddenCharacter { field: "title" })
    );
    assert_eq!(
        PreviewTitle::new("a\nb"),
        Err(ValidationError::ControlCharacter { field: "title" })
    );
    for kept in ['a', ' ', 'é', '😀', '中', '-', '\u{301}'] {
        assert!(!is_refused_in_preview(kept), "{kept:?}");
    }
}

#[test]
fn preview_text_blanks() {
    assert!(PreviewTitle::new("un titre de page").is_ok());
    for text in [" bord", "bord ", "deux  espaces", " "] {
        assert_eq!(
            PreviewTitle::new(text),
            Err(ValidationError::Untrimmed { field: "title" }),
            "{text:?}"
        );
        assert!(rejects::<PreviewTitle>(json!(text)), "{text:?}");
    }
}

#[test]
fn preview_text_combining_marks() {
    let four = format!("e{}", "\u{301}".repeat(4));
    let five = format!("e{}", "\u{301}".repeat(5));
    assert!(PreviewTitle::new(four.clone()).is_ok());
    assert!(accepts::<PreviewTitle>(json!(four)));
    assert_eq!(
        PreviewTitle::new(five.clone()),
        Err(ValidationError::ForbiddenCharacter { field: "title" })
    );
    assert!(rejects::<PreviewTitle>(json!(five)));
    // Marks of several categories (Mn, Mc, Me) count in the same run.
    let mixed = "a\u{301}\u{903}\u{20dd}\u{300}\u{301}";
    assert!(PreviewLabel::new(mixed).is_err());
    // Two runs of four, separated by a letter.
    let runs = format!("a{0}b{0}", "\u{301}".repeat(4));
    assert!(PreviewLabel::new(runs).is_ok());
    assert!(is_preview_mark('\u{301}') && !is_preview_mark('a'));
}

#[test]
fn preview_host() {
    for host in [
        "example.com",
        "xn--bcher-kva.example",
        "a-b.c_d.fr",
        "localhost",
        "203.0.114.7",
        "[2001:db8::1]",
        "[::ffff:1.2.3.4]",
    ] {
        assert!(PreviewHost::new(host).is_ok(), "{host}");
        assert!(accepts::<PreviewHost>(json!(host)), "{host}");
    }
    for host in [
        "",
        "Example.com",
        "exemple.fr.",
        ".exemple.fr",
        "a..b",
        "bücher.example",
        "-a.fr",
        "a-.fr",
        "a b.fr",
        "a.fr/x",
        "a.fr:443",
        "user@a.fr",
        "999.1.1.1",
        "1.2.3",
        "[2001:DB8::1]",
        "[a.fr]",
        "2001:db8::1",
    ] {
        assert!(PreviewHost::new(host).is_err(), "{host}");
        assert!(rejects::<PreviewHost>(json!(host)), "{host}");
    }
    let label = "a".repeat(63);
    assert!(PreviewHost::new(format!("{label}.fr")).is_ok());
    assert!(PreviewHost::new(format!("a{label}.fr")).is_err());
    let longest = [label.as_str(); 4].join(".");
    assert_eq!(longest.len(), 255);
    assert!(PreviewHost::new(&longest[2..]).is_ok());
    assert!(PreviewHost::new(&longest[1..]).is_err());
}

#[test]
fn preview_domains() {
    for domain in ["example.com", "sub.example.co.uk", "xn--bcher-kva.example"] {
        assert!(PreviewDomain::new(domain).is_ok(), "{domain}");
        assert!(accepts::<PreviewDomain>(json!(domain)), "{domain}");
    }
    for domain in [
        "",
        "com",
        "localhost",
        "Example.com",
        "evil.example.",
        "https://a.fr",
        "a.fr/x",
        "a.fr:80",
        "1.2.3.4",
        "[::1]",
        "bücher.de",
        "a b.fr",
    ] {
        assert!(PreviewDomain::new(domain).is_err(), "{domain}");
        assert!(rejects::<PreviewDomain>(json!(domain)), "{domain}");
    }
    let domains =
        |count: usize| -> Vec<Value> { (0..count).map(|n| json!(format!("d{n}.fr"))).collect() };
    assert!(accepts::<PreviewDomains>(json!(domains(
        MAX_PREVIEW_DOMAINS
    ))));
    assert!(rejects::<PreviewDomains>(json!(domains(
        MAX_PREVIEW_DOMAINS + 1
    ))));
    assert!(accepts::<PreviewDomains>(json!([])));
    assert!(rejects::<PreviewDomains>(json!(["a.fr", "b.fr", "a.fr"])));
}

#[test]
fn preview_url_as_written() {
    for url in [
        "https://exemple.fr",
        "HTTP://Exemple.fr/Chemin?q=é",
        "https://exemple.fr/\u{202e}txt.exe",
    ] {
        assert!(PreviewUrl::new(url).is_ok(), "{url}");
        assert!(accepts::<PreviewUrl>(json!(url)), "{url}");
    }
    for url in [
        "",
        "https://",
        "ftp://exemple.fr",
        "exemple.fr",
        "https://a b.fr",
        "https://a.fr\n",
        "https://a.fr\u{a0}x",
    ] {
        assert!(PreviewUrl::new(url).is_err(), "{url:?}");
        assert!(rejects::<PreviewUrl>(json!(url)), "{url:?}");
    }
    let long = |chars: usize| format!("https://a.fr/{}", "é".repeat(chars - 13));
    assert!(PreviewUrl::new(long(MAX_MESSAGE_CHARS)).is_ok());
    assert!(PreviewUrl::new(long(MAX_MESSAGE_CHARS + 1)).is_err());
}

#[test]
fn preview_address_is_printable_ascii() {
    for address in [
        "https://exemple.fr",
        "http://xn--bcher-kva.example/a%C3%A9?q=1#x",
        "https://[2001:db8::1]/",
        "https://exemple.fr/a@b?c=d@e#f@g",
    ] {
        assert!(PreviewAddress::new(address).is_ok(), "{address}");
        assert!(accepts::<PreviewAddress>(json!(address)), "{address}");
    }
    for address in [
        "",
        "https://",
        "HTTPS://exemple.fr",
        "ftp://exemple.fr",
        "https://exemple.fr/é",
        "https://exemple.fr/a b",
        "https://exemple.fr/\u{202e}",
        "https://exemple.fr/\u{200b}",
        "https://exemple.fr/\u{7f}",
        "https://user@exemple.fr/",
        "https://exemple.fr:x@evil.example/",
        "https://exemple.fr:@evil.example",
    ] {
        assert!(PreviewAddress::new(address).is_err(), "{address:?}");
        assert!(rejects::<PreviewAddress>(json!(address)), "{address:?}");
    }
    let long = |chars: usize| format!("https://a.fr/{}", "x".repeat(chars - 13));
    assert!(PreviewAddress::new(long(MAX_PREVIEW_ADDRESS_CHARS)).is_ok());
    assert!(PreviewAddress::new(long(MAX_PREVIEW_ADDRESS_CHARS + 1)).is_err());
}

#[test]
fn preview_picture_bounds() {
    assert!(PreviewPixels::new(1).is_ok());
    assert!(PreviewPixels::new(1_600).is_ok());
    assert!(PreviewPixels::new(0).is_err());
    assert!(PreviewPixels::new(1_601).is_err());
    assert!(PreviewPictureId::new("a".repeat(64)).is_ok());
    assert!(PreviewPictureId::new("a".repeat(65)).is_err());
    assert!(PreviewPictureId::new("a/b").is_err());
    let picture = |width: u64| json!({"id": "p1", "width": width, "height": 10});
    assert!(accepts::<PreviewPicture>(picture(1_600)));
    assert!(rejects::<PreviewPicture>(picture(1_601)));
    assert!(rejects::<PreviewPicture>(picture(0)));
    assert!(rejects::<PreviewPicture>(
        json!({"id": "p/1", "width": 1, "height": 1})
    ));
}

#[test]
fn constants_of_version_ten() {
    assert_eq!(
        (
            MAX_PREVIEW_TITLE_CHARS,
            MAX_PREVIEW_DESCRIPTION_CHARS,
            MAX_PREVIEW_LABEL_CHARS,
            MAX_PREVIEW_COMBINING_MARKS
        ),
        (150, 300, 64, 4)
    );
    assert_eq!(
        (MAX_PREVIEW_THUMBNAIL_PIXELS, MAX_PREVIEW_PICTURE_PIXELS),
        (400, 1_600)
    );
    assert_eq!(
        (
            MAX_PREVIEW_ADDRESS_CHARS,
            MAX_PREVIEW_HOST_CHARS,
            MAX_PREVIEW_PICTURE_ID_CHARS,
            MAX_PREVIEW_DOMAINS
        ),
        (4_096, 253, 64, 100)
    );
}
