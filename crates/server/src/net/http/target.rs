//! What a file request asks for, read from its method and path alone (F229);
//! pure logic. The identifiers come from the path, never a name: no disk path
//! is built from what is received.

use disvoice_protocol::{AvatarId, FileId, GifId, PreviewPictureId, ThemeId, UploadId};

use crate::files::Part;

/// Why a request is refused, and its status (`docs/PROTOCOL.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Unreadable request.
    BadRequest,
    /// Token missing, unknown or of a closed session.
    Unauthorized,
    /// Unknown path, upload or file, or file the session may not read.
    NotFound,
    /// Known path, other method.
    MethodNotAllowed,
    /// Part already received or being received.
    Conflict,
    /// No `Content-Length` (`chunked` included).
    LengthRequired,
    /// Length different from the announced size.
    PayloadTooLarge,
    /// Address blocked by the per-IP limit.
    TooManyRequests,
    /// Too many transfers at once for this session.
    Busy,
}

impl Refusal {
    /// HTTP status of the refusal.
    pub(crate) fn status(self) -> u16 {
        match self {
            Refusal::BadRequest => 400,
            Refusal::Unauthorized => 401,
            Refusal::NotFound => 404,
            Refusal::MethodNotAllowed => 405,
            Refusal::Conflict => 409,
            Refusal::LengthRequired => 411,
            Refusal::PayloadTooLarge => 413,
            Refusal::TooManyRequests => 429,
            Refusal::Busy => 503,
        }
    }
}

/// Route of a file request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// `PUT /uploads/<id>[/thumbnail]`.
    Upload(UploadId, Part),
    /// `GET /files/<id>[/thumbnail]`.
    File(FileId, Part),
    /// `GET /gifs/<id>[/thumbnail]` (F250).
    Gif(GifId, Part),
    /// `GET /avatars/<id>` (F303): a profile picture, without thumbnail.
    Avatar(AvatarId),
    /// `GET /previews/<id>` (F388, F428): a picture of a link preview.
    Preview(PreviewPictureId),
    /// `GET /themes/<id>` (F506): the background image of the theme of the
    /// server.
    Theme(ThemeId),
}

/// Strictly positive identifier written in decimal digits, without sign nor
/// leading zero.
fn number(text: &str) -> Option<u64> {
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    if text.is_empty() || text.len() > 19 || !digits || text.starts_with('0') {
        return None;
    }
    text.parse().ok()
}

/// `<id>` or `<id>/thumbnail`.
fn id_and_part(rest: &str) -> Option<(u64, Part)> {
    match rest.split_once('/') {
        None => Some((number(rest)?, Part::File)),
        Some((id, "thumbnail")) => Some((number(id)?, Part::Thumbnail)),
        Some(_) => None,
    }
}

/// `<id>` or `<id>/thumbnail` of a GIF: an opaque identifier, whose
/// alphabet holds no `/`, `.` nor `%`.
fn gif_and_part(rest: &str) -> Option<(GifId, Part)> {
    let (id, part) = match rest.split_once('/') {
        None => (rest, Part::File),
        Some((id, "thumbnail")) => (id, Part::Thumbnail),
        Some(_) => return None,
    };
    Some((GifId::new(id).ok()?, part))
}

/// Reads the method and the path of a file request. The query string is
/// not part of `path`.
pub(crate) fn target(method: &str, path: &str) -> Result<Target, Refusal> {
    if let Some(rest) = path.strip_prefix("/uploads/") {
        let (id, part) = id_and_part(rest).ok_or(Refusal::NotFound)?;
        if method != "PUT" {
            return Err(Refusal::MethodNotAllowed);
        }
        let id = UploadId::new(id).map_err(|_| Refusal::NotFound)?;
        return Ok(Target::Upload(id, part));
    }
    if let Some(rest) = path.strip_prefix("/files/") {
        let (id, part) = id_and_part(rest).ok_or(Refusal::NotFound)?;
        if method != "GET" {
            return Err(Refusal::MethodNotAllowed);
        }
        let id = FileId::new(id).map_err(|_| Refusal::NotFound)?;
        return Ok(Target::File(id, part));
    }
    if let Some(rest) = path.strip_prefix("/gifs/") {
        let (id, part) = gif_and_part(rest).ok_or(Refusal::NotFound)?;
        if method != "GET" {
            return Err(Refusal::MethodNotAllowed);
        }
        return Ok(Target::Gif(id, part));
    }
    if let Some(rest) = path.strip_prefix("/avatars/") {
        // An opaque identifier: its alphabet holds no `/`, `.` nor `%`.
        let id = AvatarId::new(rest).map_err(|_| Refusal::NotFound)?;
        if method != "GET" {
            return Err(Refusal::MethodNotAllowed);
        }
        return Ok(Target::Avatar(id));
    }
    if let Some(rest) = path.strip_prefix("/previews/") {
        // An opaque identifier: its alphabet holds no `/`, `.` nor `%`.
        let id = PreviewPictureId::new(rest).map_err(|_| Refusal::NotFound)?;
        if method != "GET" {
            return Err(Refusal::MethodNotAllowed);
        }
        return Ok(Target::Preview(id));
    }
    if let Some(rest) = path.strip_prefix("/themes/") {
        let id = ThemeId::from_hex(rest).map_err(|_| Refusal::NotFound)?;
        if method != "GET" {
            return Err(Refusal::MethodNotAllowed);
        }
        return Ok(Target::Theme(id));
    }
    Err(Refusal::NotFound)
}

/// Token of an `Authorization: Bearer <token>` header.
pub(crate) fn bearer(header: Option<&[u8]>) -> Option<disvoice_protocol::FileToken> {
    let value = std::str::from_utf8(header?.strip_prefix(b"Bearer ")?).ok()?;
    disvoice_protocol::FileToken::parse(value).ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::FileToken;

    use super::*;

    #[test]
    fn the_file_routes_are_read() {
        let upload = UploadId::new(12).unwrap();
        let file = FileId::new(7).unwrap();
        assert_eq!(
            target("PUT", "/uploads/12"),
            Ok(Target::Upload(upload, Part::File))
        );
        assert_eq!(
            target("PUT", "/uploads/12/thumbnail"),
            Ok(Target::Upload(upload, Part::Thumbnail))
        );
        assert_eq!(
            target("GET", "/files/7"),
            Ok(Target::File(file, Part::File))
        );
        assert_eq!(
            target("GET", "/files/7/thumbnail"),
            Ok(Target::File(file, Part::Thumbnail))
        );
    }

    #[test]
    fn gif_routes_take_an_opaque_identifier() {
        let gif = GifId::new("a1_B-c").unwrap();
        assert_eq!(
            target("GET", "/gifs/a1_B-c"),
            Ok(Target::Gif(gif.clone(), Part::File))
        );
        assert_eq!(
            target("GET", "/gifs/a1_B-c/thumbnail"),
            Ok(Target::Gif(gif, Part::Thumbnail))
        );
        for path in [
            "/gifs/",
            "/gifs/a.b",
            "/gifs/a%2Fb",
            "/gifs/a/other",
            "/gifs/a/thumbnail/",
        ] {
            assert_eq!(target("GET", path), Err(Refusal::NotFound), "{path}");
        }
        let long = format!("/gifs/{}", "a".repeat(129));
        assert_eq!(target("GET", &long), Err(Refusal::NotFound));
        assert_eq!(target("PUT", "/gifs/a"), Err(Refusal::MethodNotAllowed));
    }

    #[test]
    fn avatar_routes_take_an_opaque_identifier_without_thumbnail() {
        let avatar = AvatarId::new("0a1b_C-d").unwrap();
        assert_eq!(
            target("GET", "/avatars/0a1b_C-d"),
            Ok(Target::Avatar(avatar))
        );
        for path in [
            "/avatars/",
            "/avatars/a.b",
            "/avatars/a%2Fb",
            "/avatars/../files/1",
            "/avatars/a/thumbnail",
            "/avatars/a/",
            "/avatar/a",
        ] {
            assert_eq!(target("GET", path), Err(Refusal::NotFound), "{path}");
        }
        let long = format!("/avatars/{}", "a".repeat(129));
        assert_eq!(target("GET", &long), Err(Refusal::NotFound));
        assert_eq!(target("PUT", "/avatars/a"), Err(Refusal::MethodNotAllowed));
    }

    #[test]
    fn theme_routes_take_an_identifier_of_32_hexadecimal_characters() {
        let hex = "00112233445566778899aabbccddeeff";
        let theme = ThemeId::from_hex(hex).unwrap();
        let path = format!("/themes/{hex}");
        assert_eq!(target("GET", &path), Ok(Target::Theme(theme)));
        assert_eq!(target("PUT", &path), Err(Refusal::MethodNotAllowed));
        for path in [
            "/themes/".to_owned(),
            format!("/themes/{}", &hex[1..]),
            format!("/themes/{hex}0"),
            format!("/themes/{hex}/"),
            format!("/themes/{hex}/thumbnail"),
            format!("/themes/../themes/{hex}"),
            format!("/themes/{}zz", &hex[2..]),
            format!("/theme/{hex}"),
        ] {
            assert_eq!(target("GET", &path), Err(Refusal::NotFound), "{path}");
        }
    }

    #[test]
    fn unknown_paths_and_methods_are_refused() {
        for path in [
            "/",
            "/files/",
            "/files/0",
            "/files/07",
            "/files/-1",
            "/files/1/other",
            "/files/1/thumbnail/x",
            "/files/99999999999999999999",
            "/files/../1",
            "/uploads/a",
            "/gif/1",
        ] {
            assert_eq!(target("GET", path), Err(Refusal::NotFound), "{path}");
        }
        assert_eq!(target("DELETE", "/files/1"), Err(Refusal::MethodNotAllowed));
        assert_eq!(target("GET", "/uploads/1"), Err(Refusal::MethodNotAllowed));
        assert_eq!(target("PUT", "/files/1"), Err(Refusal::MethodNotAllowed));
    }

    #[test]
    fn only_a_bearer_token_is_read() {
        let token = FileToken::from_bytes([3; 32]);
        let header = format!("Bearer {}", token.encode());
        assert_eq!(bearer(Some(header.as_bytes())), Some(token));
        assert_eq!(bearer(None), None);
        assert_eq!(bearer(Some(token.encode().as_bytes())), None);
        assert_eq!(bearer(Some(b"Bearer short")), None);
        assert_eq!(bearer(Some(b"Basic abc")), None);
    }

    #[test]
    fn each_refusal_has_its_status() {
        assert_eq!(Refusal::LengthRequired.status(), 411);
        assert_eq!(Refusal::TooManyRequests.status(), 429);
        assert_eq!(Refusal::Busy.status(), 503);
    }
}
