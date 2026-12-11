//! File names. Received (F243): a safe name, usable on every system
//! whatever the name received, and a free name in a folder ("notes
//! (1).pdf"). Sent: my own name, changed only as much as the protocol
//! requires. Pure functions: the folder is asked through a predicate.

use disvoice_protocol::{FileName, MAX_FILE_NAME_CHARS};

/// Longest safe name, in UTF-8 bytes: systems allow 255, and a free
/// name adds " (9999)" at most.
const MAX_SAFE_BYTES: usize = 200;

/// Longest extension kept when a name is shortened, in bytes.
const MAX_KEPT_EXTENSION_BYTES: usize = 16;

/// Name given to a file whose name is empty once cleaned.
const FALLBACK_NAME: &str = "file";

/// Device names reserved by Windows, with or without an extension.
const RESERVED: [&str; 32] = [
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM0", "COM1", "COM2", "COM3", "COM4",
    "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹", "COM²", "COM³", "LPT0", "LPT1", "LPT2", "LPT3",
    "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³",
];

/// A name usable as is in a folder, on Windows, macOS and Linux: never a
/// path (separators replaced), no character Windows refuses, no control
/// or misleading character, no dot or space at either end, no reserved
/// device name, 200 bytes at most with its extension kept, never empty.
/// It is also a valid [`FileName`].
#[cfg_attr(not(test), expect(dead_code, reason = "used by the download (T81)"))]
pub(crate) fn safe_file_name(received: &str) -> String {
    let replaced: String = received.chars().map(replace_unsafe).collect();
    let mut name = shorten(trim_edges(&replaced)).to_owned();
    if name.is_empty() {
        name = FALLBACK_NAME.to_owned();
    }
    if is_reserved(&name) {
        name.insert(0, '_');
    }
    name
}

/// Name of a file I send, changed only as much as a protocol name requires:
/// separators, control and misleading characters replaced, whitespace at
/// either end removed, at most 255 characters with the extension kept.
/// `.gitignore` and `CON.txt` stay as they are: the receiver makes them
/// safe for its own disk.
pub(crate) fn upload_name(own: &str) -> Option<FileName> {
    let replaced: String = own.chars().map(replace_for_protocol).collect();
    let name = cut_chars(replaced.trim(), MAX_FILE_NAME_CHARS);
    let name = match name.trim() {
        "" | "." | ".." => FALLBACK_NAME,
        name => name,
    };
    FileName::new(name).ok()
}

/// The name with this extension instead of its own, e.g. once an image
/// is rewritten in JPEG: `photo.webp` becomes `photo.jpg`.
pub(crate) fn with_extension(name: &FileName, extension: &str) -> FileName {
    let (stem, _) = split_extension(name.as_str());
    let renamed = cut_chars(&format!("{stem}.{extension}"), MAX_FILE_NAME_CHARS);
    FileName::new(renamed).unwrap_or_else(|_| name.clone())
}

/// At most `max` characters, the extension kept when it is short.
fn cut_chars(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    let (stem, extension) = if extension.len() <= MAX_KEPT_EXTENSION_BYTES {
        (stem, extension)
    } else {
        (name, "")
    };
    let room = max.saturating_sub(extension.chars().count());
    let stem: String = stem.chars().take(room).collect();
    format!("{}{extension}", stem.trim_end())
}

fn replace_for_protocol(c: char) -> char {
    if matches!(c, '/' | '\\') || is_misleading(c) || c.is_control() {
        '_'
    } else {
        c
    }
}

/// First name not `taken` among `name`, "stem (1).ext", "stem (2).ext"…
/// up to 9,999; `None` beyond.
#[cfg_attr(not(test), expect(dead_code, reason = "used by the download (T81)"))]
pub(crate) fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    if !taken(name) {
        return Some(name.to_owned());
    }
    const MAX_NUMBER: u32 = 9_999;
    let (stem, extension) = split_extension(name);
    (1..=MAX_NUMBER)
        .map(|number| format!("{stem} ({number}){extension}"))
        .find(|candidate| !taken(candidate))
}

fn replace_unsafe(c: char) -> char {
    let forbidden = matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    if forbidden || is_misleading(c) || c.is_control() {
        '_'
    } else {
        c
    }
}

/// Line and paragraph separators, bidirectional controls: they make a
/// name look like another one.
fn is_misleading(c: char) -> bool {
    matches!(c, '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Without dots or whitespace at either end: a leading dot hides the file,
/// a trailing dot or space is dropped by Windows.
fn trim_edges(name: &str) -> &str {
    name.trim_matches(|c: char| c == '.' || c.is_whitespace())
}

/// At most [`MAX_SAFE_BYTES`], cut on a character boundary, its extension
/// kept when it is short.
fn shorten(name: &str) -> String {
    if name.len() <= MAX_SAFE_BYTES {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    let (stem, extension) = if extension.len() <= MAX_KEPT_EXTENSION_BYTES {
        (stem, extension)
    } else {
        (name, "")
    };
    let room = MAX_SAFE_BYTES - extension.len();
    let cut = floor_char_boundary(stem, room);
    let stem = trim_edges(&stem[..cut]);
    format!("{stem}{extension}")
}

/// Largest character boundary of `text` at or below `index`.
fn floor_char_boundary(text: &str, index: usize) -> usize {
    (0..=index.min(text.len()))
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0)
}

/// Stem and extension (with its dot); a leading dot does not start an
/// extension.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => name.split_at(dot),
        Some(_) | None => (name, ""),
    }
}

/// Windows reserves these device names whatever the case and the
/// extension ("con.txt" too).
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(stem))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn a_path_never_leaves_the_folder() {
        assert_eq!(safe_file_name("../x"), "_x");
        assert_eq!(safe_file_name("..\\..\\x"), "_.._x");
        assert_eq!(safe_file_name("/etc/passwd"), "_etc_passwd");
        assert_eq!(safe_file_name("C:\\x"), "C__x");
        assert_eq!(safe_file_name(".."), FALLBACK_NAME);
        assert_eq!(safe_file_name("."), FALLBACK_NAME);
    }

    #[test]
    fn windows_device_names_are_renamed() {
        assert_eq!(safe_file_name("CON"), "_CON");
        assert_eq!(safe_file_name("con.txt"), "_con.txt");
        assert_eq!(safe_file_name("LPT9.tar.gz"), "_LPT9.tar.gz");
        assert_eq!(safe_file_name("CONSOLE.txt"), "CONSOLE.txt");
        assert_eq!(safe_file_name("conin$"), "_conin$");
        assert_eq!(safe_file_name("COM¹.log"), "_COM¹.log");
        assert_eq!(safe_file_name("com0"), "_com0");
        assert_eq!(safe_file_name("LPT0.txt"), "_LPT0.txt");
    }

    #[test]
    fn an_empty_name_gets_a_fallback() {
        assert_eq!(safe_file_name(""), FALLBACK_NAME);
        assert_eq!(safe_file_name("   "), FALLBACK_NAME);
        assert_eq!(safe_file_name(" . "), FALLBACK_NAME);
    }

    #[test]
    fn control_and_misleading_characters_are_replaced() {
        assert_eq!(safe_file_name("a\nb\u{0}c"), "a_b_c");
        assert_eq!(safe_file_name("txt\u{202E}.exe"), "txt_.exe");
        assert_eq!(safe_file_name("a*b?c\"d<e>f|g:h"), "a_b_c_d_e_f_g_h");
        assert_eq!(safe_file_name(" notes.pdf. "), "notes.pdf");
    }

    #[test]
    fn a_300_character_name_is_shortened_with_its_extension() {
        let long = format!("{}.txt", "a".repeat(300));
        let safe = safe_file_name(&long);
        assert_eq!(safe.len(), MAX_SAFE_BYTES);
        assert!(safe.ends_with(".txt"));
        // Two bytes per character: cut on a boundary, never inside one.
        let accented = format!("{}.png", "é".repeat(300));
        let safe = safe_file_name(&accented);
        assert!(safe.len() <= MAX_SAFE_BYTES);
        assert!(safe.ends_with("é.png"));
        // A very long extension is not kept.
        let odd = format!("a.{}", "b".repeat(300));
        assert_eq!(safe_file_name(&odd).len(), MAX_SAFE_BYTES);
    }

    #[test]
    fn my_own_names_are_sent_as_they_are() {
        let sent = |name: &str| upload_name(name).map(FileName::into_inner);
        assert_eq!(sent(".gitignore").as_deref(), Some(".gitignore"));
        assert_eq!(sent("CON.txt").as_deref(), Some("CON.txt"));
        assert_eq!(sent("a:b?.txt").as_deref(), Some("a:b?.txt"));
        assert_eq!(sent(" notes.pdf ").as_deref(), Some("notes.pdf"));
        assert_eq!(sent("a/b\\c\n.txt").as_deref(), Some("a_b_c_.txt"));
        assert_eq!(sent("txt\u{202E}.exe").as_deref(), Some("txt_.exe"));
        assert_eq!(sent("..").as_deref(), Some(FALLBACK_NAME));
        assert_eq!(sent("").as_deref(), Some(FALLBACK_NAME));
        let long = sent(&format!("{}.pdf", "é".repeat(300))).unwrap_or_default();
        assert_eq!(long.chars().count(), MAX_FILE_NAME_CHARS);
        assert!(long.ends_with("é.pdf"));
        // 254 characters: valid, untouched.
        let fits = format!("{}.pdf", "a".repeat(250));
        assert_eq!(sent(&fits), Some(fits));
    }

    #[test]
    fn a_rewritten_image_takes_the_jpeg_extension() {
        let name = |text: &str| FileName::new(text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            with_extension(&name("photo.webp"), "jpg"),
            name("photo.jpg")
        );
        assert_eq!(with_extension(&name("capture"), "jpg"), name("capture.jpg"));
        let long = name(&format!("{}.png", "a".repeat(251)));
        assert_eq!(with_extension(&long, "jpg").as_str().chars().count(), 255);
    }

    #[test]
    fn every_safe_name_is_a_valid_protocol_name() {
        let samples = [
            "../x",
            "C:\\x",
            "CON",
            "",
            " . ",
            "a\u{2029}b",
            "photo.jpg",
            "x\u{2066}y",
        ];
        for sample in samples {
            assert!(FileName::new(safe_file_name(sample)).is_ok(), "{sample:?}");
            assert!(upload_name(sample).is_some(), "{sample:?}");
        }
        assert!(FileName::new(safe_file_name(&"é".repeat(300))).is_ok());
    }

    #[test]
    fn a_name_taken_three_times_gets_the_number_3() {
        let taken: HashSet<&str> = ["a.png", "a (1).png", "a (2).png"].into();
        let free = free_name("a.png", |name| taken.contains(name));
        assert_eq!(free.as_deref(), Some("a (3).png"));
    }

    #[test]
    fn a_free_name_is_kept_and_odd_names_are_numbered() {
        assert_eq!(free_name("a.png", |_| false).as_deref(), Some("a.png"));
        assert_eq!(
            free_name("notes", |name| name == "notes").as_deref(),
            Some("notes (1)")
        );
        assert_eq!(
            free_name(".bashrc", |name| name == ".bashrc").as_deref(),
            Some(".bashrc (1)")
        );
        assert_eq!(
            free_name("x.tar.gz", |name| name == "x.tar.gz").as_deref(),
            Some("x.tar (1).gz")
        );
        assert_eq!(free_name("a.png", |_| true), None);
    }
}
