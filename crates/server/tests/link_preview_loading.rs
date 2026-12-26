//! The load of a preview, end to end through a real server and a fake
//! world: targets and redirects checked at every step (F402, F404, F405),
//! requests that tell nothing of the member (F406), sizes (F390, F409),
//! the fixed oEmbed of YouTube (F410), the link kept as written (F417),
//! no resource of the page but its thumbnail (F419), and no temporary file
//! left (F413).

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use direct_common::direct_with;
use disvoice_protocol::PreviewContent;
use preview_common::{
    Previews, SITE_ADDRESS, eventually, no_preview, page, page_with_image, picture,
    picture_preview_of, png, preview_of, temporary_files,
};

const QUIET: Duration = Duration::from_millis(800);

/// F402, F404, F405: an `og:image` on a loopback or private address, and a
/// redirect to a private address, are refused before any connection; the
/// card comes without thumbnail, the redirected page has no preview.
#[tokio::test]
async fn refused_targets_are_never_contacted() {
    let previews = Previews::start("").await;
    previews
        .site("news.example")
        .host_at("inside.example", "10.1.2.3");
    let site = &previews.world.site;
    site.route(
        "/loopback",
        Route::page(
            "text/html",
            page_with_image("Boucle", "http://127.0.0.1/a.png"),
        ),
    );
    site.route(
        "/private",
        Route::page(
            "text/html",
            page_with_image("Privé", "http://inside.example/a.png"),
        ),
    );
    site.route("/moved", Route::redirect("http://inside.example/page"));
    site.route(
        "/metadata",
        Route::redirect("http://169.254.169.254/latest"),
    );
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    for path in ["loopback", "private"] {
        let text = format!("http://news.example/{path}");
        let sent = alice.send(general, Some(&text), &[]).await.unwrap();
        let preview = preview_of(&mut alice, sent.id).await;
        let PreviewContent::Page { thumbnail, .. } = preview.content() else {
            panic!("a page");
        };
        assert_eq!(*thumbnail, None, "{path}");
    }
    for path in ["moved", "metadata"] {
        let text = format!("http://news.example/{path}");
        alice.send(general, Some(&text), &[]).await.unwrap();
        no_preview(&mut alice, QUIET).await;
    }
    let net = &previews.world.net;
    for address in ["127.0.0.1", "10.1.2.3", "169.254.169.254"] {
        assert_eq!(net.connections_to(address), 0, "{address}");
    }
    assert_eq!(net.connections_to(SITE_ADDRESS), 4);
    previews.server.shutdown().await;
}

/// F402: an `og:image` toward each refused link of the table (another
/// scheme, another port, credentials), on the very host of the page, opens
/// no connection: the card comes without thumbnail, and the site only
/// sees the pages.
#[tokio::test]
async fn a_refused_og_image_opens_no_connection() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let refused = [
        "ftp://news.example/a.png",
        "file:///a.png",
        "gopher://news.example/a.png",
        "data:image/png;base64,iVBORw0KGgo=",
        "javascript:alert(1)",
        "http://news.example:8080/a.png",
        "https://news.example:80/a.png",
        "http://news.example:443/a.png",
        "http://a:b@news.example/a.png",
        "http://a@news.example/a.png",
    ];
    let site = &previews.world.site;
    site.route("/a.png", Route::page("image/png", png()));
    for (n, image) in refused.iter().enumerate() {
        let body = page_with_image("Article", image);
        site.route(&format!("/p{n}"), Route::page("text/html", body));
    }
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    for (n, image) in refused.iter().enumerate() {
        // Away from the rate of the member (F420).
        previews.clock.advance_seconds(60);
        let text = format!("http://news.example/p{n}");
        let sent = alice.send(general, Some(&text), &[]).await.unwrap();
        let preview = preview_of(&mut alice, sent.id).await;
        let PreviewContent::Page { thumbnail, .. } = preview.content() else {
            panic!("a page: {image}");
        };
        assert_eq!(*thumbnail, None, "{image}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let net = &previews.world.net;
    assert_eq!(net.connections(), refused.len());
    assert_eq!(net.connections_to(SITE_ADDRESS), refused.len());
    let paths = previews.paths();
    assert!(
        !paths.iter().any(|path| path.contains("a.png")),
        "{paths:?}"
    );
    previews.server.shutdown().await;
}

/// F405: the address the server announces is its own: a link to a name
/// that resolves to it is refused before any connection.
#[tokio::test]
async fn the_servers_own_address_is_refused() {
    let own = "93.184.216.77";
    let network = format!("public_audio_address = \"{own}\"");
    let previews = Previews::start_with("", &network).await;
    previews.host_at("self.example", own);
    previews
        .world
        .site
        .route("/", Route::page("text/html", page("Moi", "")));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    alice
        .send(general, Some("http://self.example/"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.world.net.connections_to(own), 0);
    previews.server.shutdown().await;
}

/// F406: the request of a load is the same byte for byte whoever posts the
/// link and wherever: nothing of the member or of the place.
#[tokio::test]
async fn the_request_tells_nothing_of_the_author_nor_the_place() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let site = &previews.world.site;
    site.route("/article", Route::page("text/html", page("Article", "")));
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let link = Some("http://news.example/article");
    let first = alice.send(general, link, &[]).await.unwrap();
    preview_of(&mut alice, first.id).await;
    previews.clock.advance_seconds(24 * 60 * 60);
    let conversation = direct_with(&mut bob, alice.user_id).await;
    let second = bob.send(conversation, link, &[]).await.unwrap();
    preview_of(&mut bob, second.id).await;
    let requests = site.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].raw, requests[1].raw);
    let names: Vec<&str> = requests[0]
        .headers
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(names, ["host", "user-agent", "accept", "accept-encoding"]);
    previews.server.shutdown().await;
}

/// F390, F409: a page of 1 MiB + 1 byte, a direct picture of
/// `max_file_bytes` + 1, and a thumbnail of `max_file_bytes` + 1 give no
/// preview at all; the sizes are those received, the `Content-Length`
/// announcing less.
#[tokio::test]
async fn beyond_a_size_limit_nothing_is_shown() {
    let previews = Previews::start("[storage]\nmax_file_mb = 1").await;
    previews.site("news.example");
    let site = &previews.world.site;
    let mut heavy = page("Lourde", "").into_bytes();
    heavy.resize(1024 * 1024 + 1, b' ');
    site.route("/heavy", Route::page("text/html", heavy));
    let mut large = png();
    large.resize(1024 * 1024 + 1, 0);
    site.route("/large.png", Route::page("image/png", large));
    site.route(
        "/thumbnail",
        Route::page("text/html", page_with_image("Vignette", "/large.png")),
    );
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    for path in ["heavy", "large.png", "thumbnail"] {
        let text = format!("http://news.example/{path}");
        alice.send(general, Some(&text), &[]).await.unwrap();
        no_preview(&mut alice, QUIET).await;
    }
    assert_eq!(temporary_files(previews.data.path()), 0);
    previews.server.shutdown().await;
}

/// A direct link to a picture gives both pictures, read again by the
/// server (F386, F388).
#[tokio::test]
async fn a_direct_picture_gives_a_thumbnail_and_a_picture() {
    let previews = Previews::start("").await;
    previews.site("pics.example");
    // Wider than a displayed picture, and no higher than needed: decoding is
    // slow without optimization.
    let jpeg = picture(1700, 200, image::ImageFormat::Jpeg);
    previews
        .world
        .site
        .route("/photo", Route::page("text/plain", jpeg));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://pics.example/photo"), &[])
        .await
        .unwrap();
    let preview = picture_preview_of(&previews, &mut alice, sent.id).await;
    let PreviewContent::Image { thumbnail, picture } = preview.content() else {
        panic!("an image: {preview:?}");
    };
    assert!(thumbnail.width.get() <= 400 && picture.width.get() <= 1600);
    previews.server.shutdown().await;
}

/// F410: a YouTube link asks the oEmbed address written in the code, and
/// its thumbnail on `ytimg.com`; the page of the video is never read. A
/// page that announces an oEmbed address does not get it asked.
#[tokio::test]
async fn youtube_goes_through_the_fixed_oembed_only() {
    let previews = Previews::start("").await;
    let world = &previews.world;
    let names = ["www.youtube.com", "i.ytimg.com"];
    world
        .net
        .tls(SITE_ADDRESS, world.authority.acceptor(&names));
    previews.site("www.youtube.com").site("i.ytimg.com");
    previews.host_at("news.example", "93.184.216.35");
    let oembed = "/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc";
    let answer = r#"{"title":"Une vidéo","author_name":"Une chaîne",
        "thumbnail_url":"https://i.ytimg.com/vi/abc/hq.jpg"}"#;
    world
        .site
        .route(oembed, Route::page("application/json", answer));
    world
        .site
        .route("/vi/abc/hq.jpg", Route::page("image/jpeg", png()));
    let announcing = page(
        "Annonce",
        "<link rel=\"alternate\" type=\"application/json+oembed\" \
         href=\"http://news.example/their-oembed\">",
    );
    world
        .site
        .route("/announcing", Route::page("text/html", announcing));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let video = alice
        .send(general, Some("https://www.youtube.com/watch?v=abc"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, video.id).await;
    let PreviewContent::Video {
        title, thumbnail, ..
    } = preview.content()
    else {
        panic!("a video: {preview:?}");
    };
    assert_eq!(title.as_str(), "Une vidéo");
    assert!(thumbnail.is_some());
    let other = alice
        .send(general, Some("http://news.example/announcing"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, other.id).await;
    assert_eq!(previews.paths(), [oembed, "/vi/abc/hq.jpg", "/announcing"]);
    previews.server.shutdown().await;
}

/// F417: after a redirect, with `og:url` and a canonical link elsewhere,
/// the preview carries the link of the message byte for byte, and no other
/// address is written in the database.
#[tokio::test]
async fn the_preview_keeps_the_link_as_written() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let site = &previews.world.site;
    site.route("/old", Route::redirect("/landing-elsewhere"));
    let head = "<meta property=\"og:url\" content=\"http://og-url.example/x\">\
                <link rel=\"canonical\" href=\"http://canonical.example/y\">";
    site.route(
        "/landing-elsewhere",
        Route::page("text/html", page("Arrivée", head)),
    );
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let link = "http://NEWS.example/old";
    let sent = alice.send(general, Some(link), &[]).await.unwrap();
    let preview = preview_of(&mut alice, sent.id).await;
    assert_eq!(preview.url().as_str().as_bytes(), link.as_bytes());
    assert_eq!(preview.address().as_str(), "http://news.example/old");
    previews.server.shutdown().await;
    for entry in std::fs::read_dir(previews.data.path()).unwrap().flatten() {
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        // The journal files of SQLite may go meanwhile.
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        for other in ["og-url.example", "canonical.example", "landing-elsewhere"] {
            let found = bytes.windows(other.len()).any(|w| w == other.as_bytes());
            assert!(!found, "{other} in {:?}", entry.file_name());
        }
    }
}

/// F419: of a page full of scripts, styles, frames, icons and a refresh,
/// only the thumbnail is loaded: one request more than the page.
#[tokio::test]
async fn only_the_thumbnail_of_a_page_is_loaded() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let site = &previews.world.site;
    let head = "<script src=\"/script.js\"></script>\
                <link rel=\"stylesheet\" href=\"/style.css\">\
                <link rel=\"icon\" href=\"/favicon.ico\">\
                <meta http-equiv=\"refresh\" content=\"0; url=/refresh\">\
                <meta property=\"og:image\" content=\"/thumbnail.png\">";
    let body = page("Riche", head).replace(
        "<p>corps</p>",
        "<iframe src=\"/frame\"></iframe><img src=\"/img.png\"><script>fetch('/xhr')</script>",
    );
    site.route("/rich", Route::page("text/html", body));
    site.route("/thumbnail.png", Route::page("image/png", png()));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/rich"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, sent.id).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(previews.paths(), ["/rich", "/thumbnail.png"]);
    previews.server.shutdown().await;
}

/// F413: no downloaded file is left after a success, a failure, a load cut
/// by the stop of the server, nor after a restart.
#[tokio::test]
async fn no_temporary_file_is_left() {
    let previews = Previews::start("").await;
    previews.site("pics.example");
    let site = &previews.world.site;
    site.route("/good", Route::page("image/png", png()));
    let mut broken = png();
    broken.truncate(broken.len() / 2);
    site.route("/broken", Route::page("image/png", broken));
    let mut slow = png();
    slow.resize(64 * 1024, 7);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
        slow.len()
    );
    site.route(
        "/slow",
        Route::Repeat {
            head: head.into_bytes(),
            piece: slow[..1024].to_vec(),
            times: 64,
            every: Duration::from_millis(200),
        },
    );
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let data = previews.data.path().to_path_buf();
    let good = alice
        .send(general, Some("http://pics.example/good"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, good.id).await;
    alice
        .send(general, Some("http://pics.example/broken"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    eventually(Duration::from_secs(5), || temporary_files(&data) == 0).await;
    alice
        .send(general, Some("http://pics.example/slow"), &[])
        .await
        .unwrap();
    eventually(Duration::from_secs(5), || temporary_files(&data) == 1).await;
    drop(alice);
    let previews = previews.restart().await;
    assert_eq!(temporary_files(&data), 0);
    previews.server.shutdown().await;
}
