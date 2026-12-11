//! F234 to F236: limits of the files attached to a draft.

use std::path::PathBuf;

use super::*;

const MAX: u64 = 10 * 1024 * 1024;
const EVERYONE: (Option<FilePolicy>, Role) = (Some(FilePolicy::Everyone), Role::Member);

fn name(text: &str) -> FileName {
    FileName::new(text).unwrap_or_else(|error| panic!("{error}"))
}

fn path(text: &str) -> Option<SourceKey> {
    Some(SourceKey::Path(PathBuf::from(text)))
}

/// A file of `size` bytes left on the disk at `at`.
fn on_disk(at: &str, size: u64) -> Result<Loaded, Unprepared> {
    let size = FileSize::new(size).unwrap_or_else(|error| panic!("{error}"));
    Ok(Loaded {
        body: Body::Disk {
            path: PathBuf::from(at),
            size,
        },
        preview: None,
        key: SourceKey::Path(PathBuf::from(at)),
        conversion: Conversion::Kept,
    })
}

/// Pasted bytes, known by their digest.
fn pasted(digest: u8) -> Result<Loaded, Unprepared> {
    let payload = crate::files::attach::Payload::new(vec![1, 2, 3]);
    Ok(Loaded {
        body: Body::Memory(payload.unwrap_or_else(|error| panic!("{error}"))),
        preview: None,
        key: SourceKey::Pasted([digest; 32]),
        conversion: Conversion::Kept,
    })
}

fn ids() -> impl Iterator<Item = DraftFileId> {
    std::iter::successors(Some(DraftFileId::default()), |id| Some(id.next()))
}

#[test]
fn a_sixth_file_is_refused() {
    let mut draft = DraftFiles::default();
    for (index, id) in ids().take(5).enumerate() {
        let file = format!("{index}.pdf");
        assert_eq!(draft.begin(id, name(&file), path(&file), EVERYONE), Ok(()));
    }
    let sixth = draft.begin(DraftFileId(99), name("6.pdf"), path("6.pdf"), EVERYONE);
    assert_eq!(sixth, Err(AttachRefusal::TooMany));
    assert_eq!(draft.files().len(), 5);
    // Room again once one is removed.
    assert!(draft.remove(DraftFileId(1)));
    let again = draft.begin(DraftFileId(99), name("6.pdf"), path("6.pdf"), EVERYONE);
    assert_eq!(again, Ok(()));
}

#[test]
fn a_file_just_above_the_maximum_is_refused() {
    let limits = FileLimits::default();
    assert_eq!(limits.max_file_bytes.get(), MAX);
    let mut draft = DraftFiles::default();
    let [at_max, above, huge] = [DraftFileId(1), DraftFileId(2), DraftFileId(3)];
    for (id, file) in [(at_max, "a"), (above, "b"), (huge, "c")] {
        assert_eq!(draft.begin(id, name(file), path(file), EVERYONE), Ok(()));
    }
    assert_eq!(draft.finish(at_max, on_disk("a", MAX), limits), Ok(()));
    let refused = draft.finish(above, on_disk("b", MAX + 1), limits);
    assert_eq!(refused, Err(AttachRefusal::TooLarge(limits.max_file_bytes)));
    // Above what the protocol can describe: refused the same way.
    let oversized = draft.finish(huge, Err(Unprepared::Oversized), limits);
    assert_eq!(
        oversized,
        Err(AttachRefusal::TooLarge(limits.max_file_bytes))
    );
    assert_eq!(draft.files().len(), 1);
    let DraftFileStatus::Ready(ready) = &draft.files()[0].status else {
        panic!("not ready");
    };
    assert_eq!(ready.size().get(), MAX);
    assert_eq!(ready.content(), UploadContent::File, "not an image");
}

#[test]
fn an_empty_file_is_refused() {
    let mut draft = DraftFiles::default();
    assert_eq!(
        draft.begin(DraftFileId(1), name("e"), path("e"), EVERYONE),
        Ok(())
    );
    let empty = draft.finish(
        DraftFileId(1),
        Err(Unprepared::Empty),
        FileLimits::default(),
    );
    assert_eq!(empty, Err(AttachRefusal::Empty));
    assert!(draft.files().is_empty());
}

#[test]
fn the_same_file_is_not_attached_twice() {
    let mut draft = DraftFiles::default();
    let first = draft.begin(DraftFileId(1), name("a"), path("/x/a"), EVERYONE);
    assert_eq!(first, Ok(()));
    let again = draft.begin(DraftFileId(2), name("a"), path("/x/a"), EVERYONE);
    assert_eq!(again, Err(AttachRefusal::Duplicate));
    // The same pasted image twice: known once read.
    let limits = FileLimits::default();
    for id in [DraftFileId(3), DraftFileId(4)] {
        assert_eq!(draft.begin(id, name("image.png"), None, EVERYONE), Ok(()));
    }
    assert_eq!(draft.finish(DraftFileId(3), pasted(7), limits), Ok(()));
    let second = draft.finish(DraftFileId(4), pasted(7), limits);
    assert_eq!(second, Err(AttachRefusal::Duplicate));
    assert_eq!(draft.files().len(), 2);
}

#[test]
fn files_are_refused_where_i_may_not_send_them() {
    let cases = [
        (Some(FilePolicy::Everyone), Role::Member, true),
        (Some(FilePolicy::Admins), Role::Member, false),
        (Some(FilePolicy::Admins), Role::Admin, true),
        (Some(FilePolicy::Nobody), Role::Admin, false),
        (None, Role::Admin, false),
    ];
    for (policy, role, allowed) in cases {
        let mut draft = DraftFiles::default();
        let begun = draft.begin(DraftFileId(1), name("a"), path("a"), (policy, role));
        let expected = if allowed {
            Ok(())
        } else {
            Err(AttachRefusal::NotAllowed)
        };
        assert_eq!(begun, expected, "{policy:?} {role:?}");
    }
}

#[test]
fn an_unreadable_or_refused_file_leaves_the_draft_with_its_name() {
    let mut draft = DraftFiles::default();
    let limits = FileLimits::default();
    assert_eq!(
        draft.begin(DraftFileId(1), name("a.pdf"), path("a"), EVERYONE),
        Ok(())
    );
    let outcome = draft.finish(DraftFileId(1), Err(Unprepared::Unreadable), limits);
    assert_eq!(outcome, Err(AttachRefusal::Unreadable("a.pdf".into())));
    assert_eq!(
        draft.begin(DraftFileId(2), name("b.png"), path("b"), EVERYONE),
        Ok(())
    );
    let image = Unprepared::Image(ImageRefusal::TooManyPixels);
    let outcome = draft.finish(DraftFileId(2), Err(image), limits);
    let expected = AttachRefusal::Image("b.png".into(), ImageRefusal::TooManyPixels);
    assert_eq!(outcome, Err(expected));
    assert!(draft.files().is_empty());
    // Removed while being prepared: its outcome is forgotten, even a refusal.
    assert_eq!(
        draft.begin(DraftFileId(3), name("c"), path("c"), EVERYONE),
        Ok(())
    );
    assert!(draft.remove(DraftFileId(3)));
    let late = draft.finish(DraftFileId(3), Err(Unprepared::Empty), limits);
    assert_eq!(late, Ok(()));
    assert!(draft.files().is_empty());
}

#[test]
fn an_image_rewritten_in_jpeg_takes_the_jpeg_extension() {
    let mut draft = DraftFiles::default();
    let begun = draft.begin(DraftFileId(1), name("photo.webp"), path("p"), EVERYONE);
    assert_eq!(begun, Ok(()));
    let converted = on_disk("p", 10).map(|loaded| Loaded {
        conversion: Conversion::ToJpeg,
        ..loaded
    });
    assert_eq!(
        draft.finish(DraftFileId(1), converted, FileLimits::default()),
        Ok(())
    );
    assert_eq!(draft.files()[0].name, name("photo.jpg"));
}
