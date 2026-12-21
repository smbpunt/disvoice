use disvoice_protocol::PreviewUrl;

use super::*;

fn link(raw: &str) -> Link {
    Link::new(PreviewUrl::new(raw).unwrap()).unwrap()
}

fn answer(body: &str) -> Option<Reading> {
    read(&Response {
        status: STATUS_OK,
        content_type: Some("application/json"),
        body: body.as_bytes(),
    })
}

#[test]
fn the_four_hosts_are_recognized_and_no_other() {
    for raw in [
        "https://youtube.com/watch?v=a",
        "https://www.youtube.com/watch?v=a",
        "http://m.youtube.com/watch?v=a",
        "https://youtu.be/a",
        "https://WWW.YouTube.com./watch?v=a",
    ] {
        assert!(is_youtube(&link(raw)), "{raw}");
    }
    for raw in [
        "https://youtube.com.evil.example/watch?v=a",
        "https://evilyoutube.com/watch?v=a",
        "https://music.youtube.com/watch?v=a",
        "https://youtube.co/watch?v=a",
    ] {
        assert!(!is_youtube(&link(raw)), "{raw}");
        assert_eq!(oembed_request(&link(raw)), None, "{raw}");
    }
}

#[test]
fn the_request_has_a_fixed_host_and_path_whatever_the_link() {
    for raw in [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/x?url=https://evil.example/&format=xml",
        "https://www.youtube.com/watch?v=a&url=https%3A%2F%2Fevil.example#url=https://evil.example",
        "https://youtube.com/@evil.example/../../oembed?url=x",
        "https://m.youtube.com/watch?v=a\u{202E}b",
    ] {
        let link = link(raw);
        let request = oembed_request(&link).unwrap();
        assert_eq!(request.scheme(), "https");
        assert_eq!(request.host_str(), Some("www.youtube.com"));
        assert_eq!(request.port(), None);
        assert_eq!(request.path(), "/oembed");
        assert_eq!(request.fragment(), None);
        let pairs: Vec<(String, String)> = request.query_pairs().into_owned().collect();
        assert_eq!(
            pairs,
            [
                ("format".to_owned(), "json".to_owned()),
                ("url".to_owned(), link.address().as_str().to_owned()),
            ],
            "{raw}"
        );
    }
}

#[test]
fn the_answer_gives_title_channel_and_thumbnail() {
    let reading = answer(
        r#"{"title":"Never \u202egonna\n give","author_name":"  Rick  ","type":"video",
            "thumbnail_url":"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg","html":"<iframe>"}"#,
    )
    .unwrap();
    let Card::Video { title, author } = &reading.card else {
        panic!("not a video: {reading:?}");
    };
    assert_eq!(title.as_str(), "Never gonna give");
    assert_eq!(author.as_ref().map(|a| a.as_str()), Some("Rick"));
    assert_eq!(
        reading.thumbnail.map(String::from).as_deref(),
        Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
    );
}

#[test]
fn thumbnails_announced_elsewhere_are_not_kept() {
    for (raw, kept) in [
        ("https://ytimg.com/a.jpg", true),
        ("https://i.ytimg.com/a.jpg", true),
        ("https://i9.YTIMG.com/vi/a.jpg", true),
        ("https://evilytimg.com/a.jpg", false),
        ("https://ytimg.com.evil.example/a.jpg", false),
        ("http://i.ytimg.com/a.jpg", false),
        ("https://i.ytimg.com:8443/a.jpg", false),
        ("https://user@i.ytimg.com/a.jpg", false),
        ("https://i.ytimg.com./a.jpg", false),
        ("https://.ytimg.com/a.jpg", false),
        ("//i.ytimg.com/a.jpg", false),
        ("data:image/png;base64,AAAA", false),
        ("https://192.0.2.1/a.jpg", false),
    ] {
        let body = serde_json::json!({ "title": "t", "thumbnail_url": raw }).to_string();
        assert_eq!(answer(&body).unwrap().thumbnail.is_some(), kept, "{raw}");
    }
}

#[test]
fn a_failed_answer_gives_no_preview() {
    let good = r#"{"title":"t"}"#;
    assert!(answer(good).is_some());
    let not_found = Response {
        status: 404,
        content_type: Some("application/json"),
        body: good.as_bytes(),
    };
    assert_eq!(read(&not_found), None);
    for body in [
        "",
        "Not Found",
        "[]",
        r#"{"title":42}"#,
        r#"{"title":" \u200b "}"#,
        r#"{"author_name":"a"}"#,
        r#"{"title":"t""#,
    ] {
        assert_eq!(answer(body), None, "{body}");
    }
    let padded = format!(
        r#"{{"title":"t","pad":"{}"}}"#,
        "x".repeat(MAX_OEMBED_BYTES)
    );
    assert_eq!(answer(&padded), None);
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    assert_eq!(answer(&deep), None);
}
