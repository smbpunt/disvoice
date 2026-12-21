use disvoice_protocol::{PreviewContent, PreviewUrl};

use super::*;
use crate::link_preview::link::Link;

fn page_url() -> Url {
    Url::parse("https://evil.example/articles/one.html").unwrap()
}

fn read_html(html: &str) -> Option<Reading> {
    read_bytes(html.as_bytes(), None)
}

fn read_bytes(body: &[u8], content_type: Option<&str>) -> Option<Reading> {
    let response = Response {
        status: STATUS_OK,
        content_type,
        body,
    };
    read(&page_url(), &response)
}

/// Texts of a page card: site name, title, description.
fn texts(reading: &Reading) -> (Option<&str>, &str, Option<&str>) {
    match &reading.card {
        Card::Page {
            site_name,
            title,
            description,
        } => (
            site_name.as_ref().map(|s| s.as_str()),
            title.as_str(),
            description.as_ref().map(|d| d.as_str()),
        ),
        Card::Video { .. } => panic!("not a page"),
    }
}

fn thumbnail(reading: &Reading) -> Option<&str> {
    reading.thumbnail.as_ref().map(Url::as_str)
}

#[test]
fn open_graph_comes_before_the_title_and_the_description() {
    let html = r#"<html><head><title>Plain title</title>
        <meta name="description" content="Plain description">
        <meta property="og:title" content="OG title">
        <meta property="og:description" content="OG description">
        <meta property="og:site_name" content="Site">
        <meta property="og:image" content="/img/a.png"></head><body></body></html>"#;
    let reading = read_html(html).unwrap();
    assert_eq!(
        texts(&reading),
        (Some("Site"), "OG title", Some("OG description"))
    );
    assert_eq!(thumbnail(&reading), Some("https://evil.example/img/a.png"));
}

#[test]
fn without_open_graph_the_title_and_the_description_are_read() {
    let html = "<HTML><HEAD><TITLE>\n  Plain &amp; simple\n</TITLE>\
        <META NAME=Description CONTENT='A page.'></HEAD>";
    let reading = read_html(html).unwrap();
    assert_eq!(texts(&reading), (None, "Plain & simple", Some("A page.")));
    assert_eq!(thumbnail(&reading), None);
    // An Open Graph title empty after cleaning falls back to the title.
    let html = "<head><meta property=og:title content=' &#x200B; '><title>T</title></head>";
    assert_eq!(texts(&read_html(html).unwrap()).1, "T");
}

#[test]
fn a_page_without_title_has_no_preview() {
    for html in [
        "<html><head><meta property=og:description content=d></head></html>",
        "<html><head><title> \u{202E} </title></head></html>",
        "<html><head></head><body><title>In the body</title></body></html>",
        "<html><head><meta property=og:image content=/a.png></head></html>",
        "",
    ] {
        assert_eq!(read_html(html), None, "{html}");
    }
}

#[test]
fn only_a_200_answer_is_read() {
    let html = b"<head><title>Error page</title></head>";
    for status in [201, 203, 204, 206, 301, 304, 400, 403, 404, 410, 500, 503] {
        let response = Response {
            status,
            content_type: Some("text/html"),
            body: html,
        };
        assert_eq!(read(&page_url(), &response), None, "{status}");
    }
    assert!(read_bytes(html, Some("text/html")).is_some());
}

#[test]
fn a_page_over_the_limit_is_refused() {
    let mut body = b"<head><title>T</title></head>".to_vec();
    body.resize(MAX_PAGE_BYTES, b' ');
    assert!(read_bytes(&body, None).is_some());
    body.push(b' ');
    assert_eq!(read_bytes(&body, None), None);
}

#[test]
fn the_charset_of_the_page_is_applied() {
    let latin = b"<head><meta charset=iso-8859-1><title>Caf\xe9 &eacute;t\xe9</title></head>";
    assert_eq!(texts(&read_bytes(latin, None).unwrap()).1, "Café été");
    let koi8 = b"<head><title>\xf0\xd2\xc9\xd7\xc5\xd4</title></head>";
    let reading = read_bytes(koi8, Some("text/html; charset=KOI8-R")).unwrap();
    assert_eq!(texts(&reading).1, "Привет");
    let equiv = b"<head><meta http-equiv=Content-Type content='text/html; charset=koi8-r'>\
        <title>\xf0\xd2\xc9\xd7\xc5\xd4</title></head>";
    assert_eq!(texts(&read_bytes(equiv, None).unwrap()).1, "Привет");
    let fallback = b"<head><title>Caf\xe9</title></head>";
    assert_eq!(texts(&read_bytes(fallback, None).unwrap()).1, "Café");
    let mut utf16 = vec![0xFE, 0xFF];
    for unit in "<head><title>Été</title></head>".encode_utf16() {
        utf16.extend_from_slice(&unit.to_be_bytes());
    }
    assert_eq!(texts(&read_bytes(&utf16, None).unwrap()).1, "Été");
}

#[test]
fn trapped_texts_of_a_page_are_cleaned() {
    let long = "x".repeat(10_000);
    let html = format!(
        "<head><title>A &amp;lt;b&amp;gt; &#x202E;gpj.exe\u{E0041}{}</title>\
         <meta property=og:description content=\"{long}\">\
         <meta property=og:site_name content=\"{long}\"></head>",
        "\u{0301}".repeat(50),
    );
    let reading = read_html(&html).unwrap();
    let (site_name, title, description) = texts(&reading);
    assert_eq!(
        title,
        format!("A &lt;b&gt; gpj.exe{}", "\u{0301}".repeat(4))
    );
    assert_eq!(description.unwrap().chars().count(), 300);
    assert_eq!(site_name.unwrap().chars().count(), 64);
}

#[test]
fn addresses_read_in_the_page_are_ignored_except_og_image() {
    let html = r#"<html><head>
        <meta property="og:url" content="https://other.example/">
        <link rel="canonical" href="https://other.example/canonical">
        <link rel="alternate" type="application/json+oembed"
              href="https://other.example/oembed?url=x">
        <meta http-equiv="refresh" content="0; url=https://other.example/refresh">
        <link rel="icon" href="https://other.example/favicon.ico">
        <link rel="stylesheet" href="https://other.example/style.css">
        <style>@import url(https://other.example/import.css);</style>
        <script src="https://other.example/script.js"></script>
        <script>fetch("https://other.example/fetch"); /* <meta property=og:image content=x> */</script>
        <noscript><meta property="og:image" content="https://other.example/noscript.png"></noscript>
        <iframe src="https://other.example/frame"></iframe>
        <title>PayPal</title>
        <meta property="og:site_name" content="PayPal">
        <meta property="og:image" content="https://img.example/thumb.png">
        </head><body><img src="https://other.example/body.png"></body></html>"#;
    let reading = read_html(html).unwrap();
    assert_eq!(thumbnail(&reading), Some("https://img.example/thumb.png"));
    let without_image = html.replace(
        r#"<meta property="og:image" content="https://img.example/thumb.png">"#,
        "",
    );
    assert_eq!(thumbnail(&read_html(&without_image).unwrap()), None);
    // The preview keeps the link of the message, to the byte, and its host.
    let raw = "https://Evil.example/pay\u{202E}pal";
    let link = Link::new(PreviewUrl::new(raw).unwrap()).unwrap();
    let preview = link.into_preview(reading.card.into_content(None)).unwrap();
    assert_eq!(preview.url().as_str(), raw);
    assert_eq!(
        preview.address().as_str(),
        "https://evil.example/pay%E2%80%AEpal"
    );
    assert_eq!(preview.host().as_str(), "evil.example");
    let PreviewContent::Page { site_name, .. } = preview.content() else {
        panic!("not a page");
    };
    assert_eq!(site_name.as_ref().map(|s| s.as_str()), Some("PayPal"));
}

#[test]
fn a_relative_thumbnail_is_read_from_the_final_address() {
    let page = page_url();
    let resolved = |raw: &str| resolve_thumbnail(&page, raw).map(String::from);
    assert_eq!(
        resolved("thumb.png").as_deref(),
        Some("https://evil.example/articles/thumb.png")
    );
    assert_eq!(
        resolved("//cdn.example/a.png").as_deref(),
        Some("https://cdn.example/a.png")
    );
    assert_eq!(
        resolved(" ../a b.png ").as_deref(),
        Some("https://evil.example/a%20b.png")
    );
    assert_eq!(
        resolved("http://cdn.example/a.png").as_deref(),
        Some("http://cdn.example/a.png")
    );
    for refused in [
        "",
        "  ",
        "javascript:alert(1)",
        "data:image/png;base64,AA",
        "file:///etc/passwd",
        "ftp://a.example/a.png",
        "http://[::1",
    ] {
        assert_eq!(resolved(refused), None, "{refused}");
    }
    let html = "<head><title>T</title><meta property=og:image content='a.png?x=1&amp;y=2'></head>";
    assert_eq!(
        thumbnail(&read_html(html).unwrap()),
        Some("https://evil.example/articles/a.png?x=1&y=2")
    );
    let long = format!(
        "<head><title>T</title><meta property=og:image content='/{}'></head>",
        "a".repeat(5000)
    );
    assert_eq!(thumbnail(&read_html(&long).unwrap()), None);
}
