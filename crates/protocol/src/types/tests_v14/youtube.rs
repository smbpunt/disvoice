//! F515: the links of YouTube, and everything that looks like them.

use super::*;

const ID: &str = "dQw4w9WgXcQ";
const LIST: &str = "PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf";

fn parsed(link: &str) -> Result<YoutubeLink, LinkRefusal> {
    YoutubeLink::parse(link)
}

#[test]
fn a_video_id_has_eleven_characters() {
    for (id, accepted) in [
        (ID, true),
        ("-----------", true),
        ("___________", true),
        ("0123456789", false),
        ("012345678901", false),
        ("", false),
        ("dQw4w9WgXc ", false),
        ("dQw4w9WgXc\n", false),
        ("dQw4w9WgXc&", false),
        ("dQw4w9WgXc/", false),
        ("dQw4w9WgXc%", false),
        ("dQw4w9WgXc.", false),
        // 11 characters, but not among those of YouTube.
        ("ééééééééééé", false),
        ("dQw4w9WgXc\u{0421}", false),
    ] {
        assert_eq!(VideoId::new(id).is_ok(), accepted, "{id:?}");
        assert_eq!(accepts::<VideoId>(json!(id)), accepted, "{id:?}");
    }
    assert!(!accepts::<VideoId>(json!(12_345_678_901_u64)));
}

#[test]
fn a_playlist_id_has_at_most_sixty_four_characters() {
    for (id, accepted) in [
        ("a".to_owned(), true),
        (LIST.to_owned(), true),
        ("-".repeat(64), true),
        ("a".repeat(65), false),
        (String::new(), false),
        ("PL a".to_owned(), false),
        ("PL/a".to_owned(), false),
        ("../a".to_owned(), false),
        // The mixes, whatever they start from.
        ("RD".to_owned(), false),
        ("RDdQw4w9WgXcQ".to_owned(), false),
        ("RDMMdQw4w9WgXcQ".to_owned(), false),
        ("RDCLAK5uy_a".to_owned(), false),
        ("PLRD".to_owned(), true),
        ("rda".to_owned(), true),
    ] {
        assert_eq!(PlaylistId::new(&*id).is_ok(), accepted, "{id:?}");
        assert_eq!(accepts::<PlaylistId>(json!(id)), accepted, "{id:?}");
    }
}

/// Every form of F515, on every host, with and without its scheme.
#[test]
fn links_of_videos_are_read() {
    let video = Ok(YoutubeLink::Video(video(ID)));
    let hosts = [
        "youtube.com",
        "www.youtube.com",
        "m.youtube.com",
        "music.youtube.com",
        "WWW.YouTube.COM",
    ];
    let paths = [
        format!("/watch?v={ID}"),
        format!("/watch/?v={ID}"),
        format!("/shorts/{ID}"),
        format!("/live/{ID}"),
        format!("/embed/{ID}"),
        format!("/embed/{ID}/"),
        // The start time and everything else are ignored.
        format!("/watch?v={ID}&t=42s"),
        format!("/watch?app=desktop&si=a%20b&v={ID}#t=1m"),
        format!("/watch?v={ID}&v=autre"),
        format!("/shorts/{ID}?feature=share"),
        format!("/live/{ID}#a?v=b"),
        // A video in a playlist: the video alone.
        format!("/watch?v={ID}&list={LIST}&index=3"),
        format!("/watch?list={LIST}&v={ID}"),
        format!("/embed/{ID}?list={LIST}"),
        // A video in a mix: the video alone.
        format!("/watch?v={ID}&list=RD{ID}&start_radio=1"),
    ];
    for scheme in ["https://", "http://", "HTTPS://", ""] {
        for host in hosts {
            for path in &paths {
                let link = format!("{scheme}{host}{path}");
                assert_eq!(parsed(&link), video, "{link}");
            }
        }
        for path in ["", "/", "?t=42", "?si=a&t=42", "#a", "/?list=PLa"] {
            let link = format!("{scheme}youtu.be/{ID}{path}");
            assert_eq!(parsed(&link), video, "{link}");
        }
    }
    assert_eq!(parsed(&format!("  https://youtu.be/{ID}\n")), video);
}

#[test]
fn links_of_playlists_are_read() {
    let playlist = Ok(YoutubeLink::Playlist(PlaylistId::new(LIST).unwrap()));
    for path in [
        format!("playlist?list={LIST}"),
        format!("playlist?si=a&list={LIST}"),
        // Eleven characters, but no video.
        format!("embed/videoseries?list={LIST}"),
    ] {
        let link = format!("https://www.youtube.com/{path}");
        assert_eq!(parsed(&link), playlist, "{link}");
    }
}

/// Links to YouTube that designate nothing to play.
#[test]
fn other_pages_of_youtube_are_refused() {
    let long = "a".repeat(100_000);
    for link in [
        "https://www.youtube.com",
        "https://www.youtube.com/",
        "https://www.youtube.com/@chaine",
        "https://www.youtube.com/channel/UCuAXFkgsw1L7xaCfnd5JJOw",
        "https://www.youtube.com/results?search_query=a",
        "https://www.youtube.com/embed/live_stream?channel=UCuAXFkgsw1L7xaCfnd5JJOw",
        "https://www.youtube.com/embed/videoseries",
        "https://www.youtube.com/redirect?q=https://a.fr",
        "https://www.youtube.com/attribution_link?u=%2Fwatch%3Fv%3DdQw4w9WgXcQ",
        "https://www.youtube.com/watch",
        "https://www.youtube.com/watch?v=",
        "https://www.youtube.com/watch?v=court",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQQ",
        "https://www.youtube.com/watch?V=dQw4w9WgXcQ",
        "https://www.youtube.com/watch?list=PLa",
        "https://www.youtube.com/watch#v=dQw4w9WgXcQ",
        "https://www.youtube.com//watch?v=dQw4w9WgXcQ",
        "https://www.youtube.com/shorts/dQw4w9WgXcQ/plus",
        "https://www.youtube.com/a/../watch?v=dQw4w9WgXcQ",
        "https://www.youtube.com/playlist",
        "https://www.youtube.com/playlist?list=",
        "https://www.youtube.com/playlist?list=a%20b",
        "https://www.youtube.com/playlist?list=RDdQw4w9WgXcQ",
        "https://www.youtube.com/watch?list=RDdQw4w9WgXcQ",
        "https://www.youtube.com/embed/videoseries?list=RDdQw4w9WgXcQ",
        "https://youtu.be",
        "https://youtu.be/",
        "https://youtu.be/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/dQw4w9WgXcQ/plus",
        "https://youtu.be/dQw4w9WgX%63Q",
        &format!("https://youtu.be/{long}"),
        &format!("https://www.youtube.com/watch?v={long}"),
    ] {
        let start = &link[..link.len().min(90)];
        assert_eq!(parsed(link), Err(LinkRefusal::NothingToPlay), "{start}");
    }
}

/// Hosts that only look like YouTube: the host is compared whole, without
/// user name nor port.
#[test]
fn links_to_other_sites_are_refused() {
    for host in [
        "youtube.com.pirate.fr",
        "pirate-youtube.com",
        "xyoutu.be",
        "youtu.be.pirate.fr",
        "youtube.com.",
        "youtube.fr",
        "youtube-nocookie.com",
        "www.youtube.com:443",
        "www.youtube.com:8443",
        "www.youtube.com@pirate.fr",
        "pirate.fr@www.youtube.com",
        "a:b@youtu.be",
        "www.youtube.com\\@pirate.fr",
        "www.youtube.com%2f.pirate.fr",
        // A Cyrillic letter in the middle.
        "www.y\u{043E}utube.com",
        " www.youtube.com",
        "127.0.0.1",
        "[::1]",
        "vimeo.com",
        "",
    ] {
        let link = format!("https://{host}/watch?v={ID}");
        assert_eq!(parsed(&link), Err(LinkRefusal::OtherSite), "{link}");
    }
    let hidden = format!("https://pirate.fr/?u=https://youtu.be/{ID}");
    assert_eq!(parsed(&hidden), Err(LinkRefusal::OtherSite));
}

/// Without scheme nor host of YouTube, a text is a title to search for.
#[test]
fn a_title_is_not_a_link() {
    for text in [
        "",
        "   ",
        "youtube",
        "never gonna give you up",
        "youtube.com la chanson",
        ID,
        "watch?v=dQw4w9WgXcQ",
        "//youtu.be/dQw4w9WgXcQ",
        "file:///etc/passwd",
        "javascript:alert(1)//youtu.be/dQw4w9WgXcQ",
        "ftp://youtu.be/dQw4w9WgXcQ",
        "https:/youtu.be/dQw4w9WgXcQ",
        "é".repeat(40).as_str(),
    ] {
        assert_eq!(parsed(text), Err(LinkRefusal::NotALink), "{text:?}");
    }
}
