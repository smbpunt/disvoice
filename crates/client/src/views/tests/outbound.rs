//! F427, checked on the text of the client's sources (the client has no
//! rendering in tests): the client contacts only its server. No image is
//! given by an address, which GPUI would fetch itself, and no address goes
//! to the system browser outside the warning of F387 and F295, the links of
//! a message's text, two fixed addresses and the pages of the video player,
//! written in the client as well.

use std::path::{Path, PathBuf};

/// Files that may hand an address to the system browser, and why.
const OPENERS: [(&str, &str); 5] = [
    // The warning before a link of a preview or of a profile (F295, F387).
    ("views/link_warning.rs", "the warning"),
    // The links of a message's text, as before (F201, F387).
    ("views/rich_text.rs", "the text of a message"),
    // The address of the repository, written in the client.
    ("views/about.rs", "the repository"),
    // The system's settings page, given by `disvoice_platform`.
    ("views/settings.rs", "the system settings"),
    // The pages of the video player, an enum of fixed addresses (F531, F538).
    ("views/watch_notice.rs", "the pages of the player"),
];

/// The only ways the views give an image to GPUI: a key of the picture
/// cache, filled with bytes the client fetched from its server and decoded
/// itself, or an image already decoded (a video frame).
const IMAGE_SOURCES: [&str; 2] = [
    "img(ImageSource::Resource(Resource::Embedded(",
    "img(Arc::clone(",
];

/// What makes GPUI fetch an address by itself.
const ADDRESS_SOURCES: [&str; 5] = [
    "Resource::Uri",
    "SharedUri",
    "ImageSource::from(",
    "http_client",
    "HttpClient",
];

/// Every source file of the client, with its path from `src/` and its
/// code: comment lines left out.
pub(super) fn sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut pending = vec![root.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("readable folder") {
            let path: PathBuf = entry.expect("entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let name = path.strip_prefix(&root).expect("under src");
                let name = name.to_string_lossy().replace('\\', "/");
                files.push((name, code(&std::fs::read_to_string(&path).expect("text"))));
            }
        }
    }
    assert!(files.len() > 50, "the sources are found");
    files
}

fn code(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Code of the source file `file`, from `src/`.
fn of(file: &str) -> String {
    sources()
        .into_iter()
        .find(|(name, _)| name == file)
        .map(|(_, code)| code)
        .expect("source")
}

/// This test file names what it refuses.
fn checked(name: &str) -> bool {
    name != "views/tests/outbound.rs"
}

#[test]
fn only_the_warning_and_the_text_open_a_link() {
    for (name, code) in sources().iter().filter(|(name, _)| checked(name)) {
        let opens = code.replace("on_open_urls", "").contains("open_url");
        let allowed = OPENERS.iter().any(|(file, _)| file == name);
        assert!(!opens || allowed, "{name} hands an address to the browser");
    }
    // The warning opens the address of its view, nothing else.
    let warning = of("views/link_warning.rs");
    assert_eq!(warning.matches("open_url(").count(), 1);
    assert!(warning.contains("open_link(&view.open, &view.address, ctx)"));
    // The agreement of the videos opens the fixed pages of the client.
    let notice = of("views/watch_notice.rs");
    assert_eq!(notice.matches("open_url(").count(), 1);
    assert!(notice.contains("let page = view.page;"));
    assert!(notice.contains("cx.open_url(page.address())"));
    // The card opens nothing itself: its click goes to the model.
    let card = of("views/link_preview.rs");
    assert!(!card.contains("open_url") && !card.contains("rich_text"));
    assert!(card.contains("on_click(card.open.clone())"));
}

#[test]
fn no_image_comes_from_an_address() {
    for (name, code) in sources().iter().filter(|(name, _)| checked(name)) {
        for refused in ADDRESS_SOURCES {
            assert!(!code.contains(refused), "{name}: {refused}");
        }
        for (at, _) in code.match_indices("img(") {
            let call = &code[at..];
            assert!(
                IMAGE_SOURCES
                    .iter()
                    .any(|allowed| call.starts_with(allowed)),
                "{name}: {}",
                &call[..call.len().min(60)]
            );
        }
    }
}

/// The pictures of a link preview reach GPUI the way attached images do
/// (F386, F427): by a key of the picture cache, filled with the bytes the
/// model fetched from the server by their identifiers; the image of a
/// direct link is drawn by the code of the attached images.
#[test]
fn preview_pictures_come_through_the_picture_cache() {
    let preview = of("views/link_preview.rs");
    assert!(!preview.contains("img("), "no image of its own");
    assert_eq!(preview.matches("cached(").count(), 1);
    assert!(preview.contains("key(Part::Thumbnail, shown.server, &shown.picture)"));
    assert!(preview.contains("row(std::slice::from_ref(&image.image), ctx)"));
    let attachments = of("views/attachments.rs");
    assert_eq!(
        attachments.matches("img(").count(),
        1,
        "one image source for every picture of the thread"
    );
}
