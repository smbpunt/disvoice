use std::io::{Cursor, Write};
use std::os::unix::fs::PermissionsExt;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;

/// Something to put in an archive.
enum Entry<'a> {
    File(&'a str, u32, &'a [u8]),
    Link(&'a str, &'a str),
}

use Entry::{File as Plain, Link};

const LIMITS: ArchiveLimits = ArchiveLimits {
    entries: 4,
    bytes: 1_000,
};

/// Folder with an archive of these entries in it.
fn archive(entries: &[Entry<'_>]) -> tempfile::TempDir {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for entry in entries {
        match entry {
            Plain(name, mode, content) => {
                zip.start_file(*name, options.unix_permissions(*mode))
                    .unwrap();
                zip.write_all(content).unwrap();
            }
            Link(name, target) => zip.add_symlink(*name, *target, options).unwrap(),
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    fs::write(folder.path().join("a.zip"), bytes).unwrap();
    folder
}

fn unpacked(folder: &tempfile::TempDir) -> Result<(), ArchiveError> {
    let folder = folder.path();
    unpack(&folder.join("a.zip"), &folder.join("to"), LIMITS)
}

#[test]
fn files_are_private_and_links_are_kept() {
    let folder = archive(&[
        Plain("yt-dlp", 0o755, b"program"),
        Plain("_internal/deep/library", 0o644, b"library"),
        Link("_internal/link", "deep/library"),
    ]);
    unpacked(&folder).unwrap();
    let to = folder.path().join("to");
    let mode = |name: &str| fs::metadata(to.join(name)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(""), 0o700);
    assert_eq!(mode("yt-dlp"), 0o700);
    assert_eq!(mode("_internal/deep"), 0o700);
    assert_eq!(mode("_internal/deep/library"), 0o600);
    assert_eq!(fs::read(to.join("yt-dlp")).unwrap(), b"program");
    assert_eq!(fs::read(to.join("_internal/link")).unwrap(), b"library");
}

/// F550: nothing is written outside the folder, not even through a link.
#[test]
fn nothing_leaves_the_folder() {
    for (what, entries) in [
        ("parent", vec![Plain("../out", 0o644, b"x")]),
        ("hidden parent", vec![Plain("a/../../out", 0o644, b"x")]),
        ("root", vec![Plain("/out", 0o644, b"x")]),
        ("backslash", vec![Plain("..\\out", 0o644, b"x")]),
        ("link to the parent", vec![Link("link", "../out")]),
        ("link to the root", vec![Link("link", "/etc/passwd")]),
        ("empty link", vec![Link("link", "")]),
    ] {
        let folder = archive(&entries);
        let result = unpacked(&folder);
        assert!(
            matches!(result, Err(ArchiveError::Outside)),
            "{what}: {result:?}"
        );
        assert!(!folder.path().join("out").exists(), "{what}");
        let left = fs::read_dir(folder.path().join("to")).unwrap().count();
        assert_eq!(left, 0, "{what}");
    }
}

#[test]
fn a_file_is_never_written_through_a_link() {
    let folder = archive(&[
        Plain("real/file", 0o644, b"first"),
        Link("link", "real"),
        Plain("link/other", 0o644, b"second"),
    ]);
    assert!(unpacked(&folder).is_err());
    let real = fs::read_dir(folder.path().join("to/real")).unwrap();
    assert_eq!(real.count(), 1);
}

/// F550: the number of files and their size, once unpacked, are bounded.
#[test]
fn a_huge_archive_is_refused() {
    let names = ["1", "2", "3", "4", "5"];
    let files = |count: usize, bytes| {
        let files = names[..count].iter().map(|name| Plain(name, 0o644, bytes));
        archive(&files.collect::<Vec<_>>())
    };
    unpacked(&files(4, &[0; 250])).unwrap();
    let long = "a".repeat(301);
    let link = archive(&[Link("link", &long)]);
    let bytes = [files(1, &[0; 1_001]), files(3, &[0; 334])];
    for refused in bytes.into_iter().chain([files(5, b"x"), link]) {
        let result = unpacked(&refused);
        assert!(matches!(result, Err(ArchiveError::TooLarge)), "{result:?}");
    }
}

#[test]
fn a_damaged_archive_is_refused() {
    let folder = archive(&[Plain("yt-dlp", 0o755, b"program")]);
    let path = folder.path().join("a.zip");
    let whole = fs::read(&path).unwrap();
    // The first byte of the content.
    let mut changed = whole.clone();
    changed[30 + "yt-dlp".len()] ^= 0x10;
    for bytes in [&changed[..], &whole[..whole.len() - 1], &whole[..20], b""] {
        fs::write(&path, bytes).unwrap();
        remove(&folder.path().join("to")).unwrap();
        assert!(unpacked(&folder).is_err());
    }
}
