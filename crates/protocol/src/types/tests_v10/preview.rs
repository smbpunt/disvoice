//! Forms of a link preview: page, video, image; a preview out of the rules
//! does not deserialize.

use serde_json::{Value, json};

use super::{accepts, rejects};
use crate::*;

fn picture(id: &str, side: u64) -> Value {
    json!({"id": id, "width": side, "height": side})
}

fn preview(content: Value) -> Value {
    json!({"url": "HTTPS://Exemple.fr/Été", "address": "https://exemple.fr/%C3%89t%C3%A9",
           "host": "exemple.fr", "content": content})
}

fn page() -> Value {
    json!({"kind": "page", "site_name": "Exemple", "title": "Un titre",
           "description": "Une description.", "thumbnail": picture("t1", 400)})
}

#[test]
fn the_three_forms() {
    let page = serde_json::from_value::<LinkPreview>(preview(page())).unwrap();
    assert_eq!(page.host().as_str(), "exemple.fr");
    assert_eq!(page.url().as_str(), "HTTPS://Exemple.fr/Été");
    assert_eq!(page.content().thumbnail().map(|t| t.width.get()), Some(400));
    assert_eq!(serde_json::to_value(&page).unwrap(), preview(self::page()));
    let bare = json!({"kind": "page", "site_name": null, "title": "T", "description": null,
                      "thumbnail": null});
    assert!(accepts::<LinkPreview>(preview(bare)));
    let video = json!({"kind": "video", "title": "Clip", "author": "Chaîne",
                       "thumbnail": picture("t2", 320)});
    assert!(accepts::<LinkPreview>(preview(video)));
    let video = json!({"kind": "video", "title": "Clip", "author": null, "thumbnail": null});
    assert!(accepts::<LinkPreview>(preview(video)));
    let image = json!({"kind": "image", "thumbnail": picture("t3", 400),
                       "picture": picture("p3", 1_600)});
    assert!(accepts::<LinkPreview>(preview(image)));
}

#[test]
fn nullable_fields_are_required() {
    for field in ["site_name", "description", "thumbnail"] {
        let mut content = page();
        content.as_object_mut().unwrap().remove(field);
        assert!(rejects::<LinkPreview>(preview(content)), "{field}");
    }
    let video = json!({"kind": "video", "title": "Clip", "thumbnail": null});
    assert!(rejects::<LinkPreview>(preview(video)));
    for field in ["url", "address", "host", "content"] {
        let mut whole = preview(page());
        whole.as_object_mut().unwrap().remove(field);
        assert!(rejects::<LinkPreview>(whole), "{field}");
    }
}

#[test]
fn a_preview_out_of_the_rules_is_refused() {
    let with = |field: &str, value: Value| {
        let mut content = page();
        content[field] = value;
        preview(content)
    };
    // A page without a title has no preview (F384).
    assert!(rejects::<LinkPreview>(with("title", Value::Null)));
    assert!(rejects::<LinkPreview>(with("title", json!(""))));
    assert!(rejects::<LinkPreview>(with(
        "title",
        json!("x".repeat(151))
    )));
    assert!(rejects::<LinkPreview>(with("title", json!("a\u{202e}b"))));
    assert!(rejects::<LinkPreview>(with("title", json!("deux\nlignes"))));
    assert!(rejects::<LinkPreview>(with(
        "description",
        json!("x".repeat(301))
    )));
    assert!(rejects::<LinkPreview>(with(
        "description",
        json!("a\u{200b}b")
    )));
    assert!(rejects::<LinkPreview>(with(
        "site_name",
        json!("x".repeat(65))
    )));
    assert!(rejects::<LinkPreview>(with("site_name", json!(" Exemple"))));
    // A thumbnail fits in 400 × 400 pixels (F388).
    assert!(rejects::<LinkPreview>(with("thumbnail", picture("t", 401))));
    let image = json!({"kind": "image", "thumbnail": picture("t", 401),
                       "picture": picture("p", 1_600)});
    assert!(rejects::<LinkPreview>(preview(image)));
    let image = json!({"kind": "image", "thumbnail": picture("t", 400),
                       "picture": picture("p", 1_601)});
    assert!(rejects::<LinkPreview>(preview(image)));
    let unknown = json!({"kind": "audio", "title": "Son"});
    assert!(rejects::<LinkPreview>(preview(unknown)));
}

#[test]
fn the_host_is_the_host_of_the_address() {
    let with = |address: &str, host: &str| {
        json!({"url": "https://exemple.fr", "address": address, "host": host,
               "content": page()})
    };
    for (address, host) in [
        ("https://exemple.fr", "exemple.fr"),
        ("https://exemple.fr/", "exemple.fr"),
        ("http://exemple.fr?q", "exemple.fr"),
        ("http://exemple.fr#x", "exemple.fr"),
        ("http://exemple.fr:80/", "exemple.fr"),
        ("https://[2001:db8::1]/a", "[2001:db8::1]"),
        ("https://203.0.114.7/", "203.0.114.7"),
    ] {
        assert!(
            accepts::<LinkPreview>(with(address, host)),
            "{address} {host}"
        );
    }
    for (address, host) in [
        ("https://exemple.fr.evil.example/", "exemple.fr"),
        ("https://evil.example/exemple.fr", "exemple.fr"),
        ("https://exemple.fr@evil.example/", "exemple.fr"),
        ("https://exemple.fr/", "exemple.f"),
        ("https://exemple.frx/", "exemple.fr"),
        ("https://exemple.fr/", "autre.fr"),
        ("https://exemple.fr:x/", "exemple.fr"),
        ("https://exemple.fr:80x/", "exemple.fr"),
    ] {
        assert!(
            rejects::<LinkPreview>(with(address, host)),
            "{address} {host}"
        );
    }
    let built = LinkPreview::new(
        PreviewUrl::new("https://a.fr").unwrap(),
        PreviewAddress::new("https://a.fr/").unwrap(),
        PreviewHost::new("b.fr").unwrap(),
        PreviewContent::Video {
            title: PreviewTitle::new("Clip").unwrap(),
            author: None,
            thumbnail: None,
        },
    );
    assert_eq!(built, Err(ValidationError::Inconsistent { field: "host" }));
}
