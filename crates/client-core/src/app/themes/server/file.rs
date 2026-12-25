//! Form of the file of the copy of a server's theme, in one file so that
//! writing it is a single rename. In order: the SHA-256 of all that follows
//! its line, a line of JSON that says whose theme it is, the values as the
//! server gave them, and the image up to the end, if it is at hand.

use disvoice_protocol::{MAX_THEME_BACKGROUND_BYTES, MAX_THEME_BYTES, ThemeId, ThemeValues};
use serde::{Deserialize, Serialize};

use super::super::file::{line, sealed, unsealed};
use super::image::check_file;
use super::{CopyImage, ServerCopy};
use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;

/// Room for the two lines before the values: a digest, then an address of 253
/// characters and a port, an identifier, an image and a length.
const MAX_HEAD_BYTES: u64 = 1024;

/// Greatest weight of a file.
pub(super) const MAX_FILE_BYTES: u64 =
    MAX_HEAD_BYTES + MAX_THEME_BYTES as u64 + MAX_THEME_BACKGROUND_BYTES;

/// The line of JSON.
#[derive(Serialize, Deserialize)]
struct Head {
    address: String,
    theme: ThemeId,
    image: CopyImage,
    /// Bytes of the values.
    values: usize,
}

/// What a file holds.
#[derive(Debug)]
pub(super) struct Kept {
    pub(super) address: ServerAddress,
    pub(super) copy: ServerCopy,
    pub(super) picture: Option<BackdropPicture>,
}

/// The file of the copy of the server at `address`; `picture` is its image,
/// if its state says that it is kept.
pub(super) fn encode(
    address: &ServerAddress,
    copy: &ServerCopy,
    picture: Option<&BackdropPicture>,
) -> serde_json::Result<Vec<u8>> {
    let values = copy.values.as_str().as_bytes();
    let head = Head {
        address: address.to_string(),
        theme: copy.id,
        image: copy.image,
        values: values.len(),
    };
    let head = serde_json::to_vec(&head)?;
    let image = picture.map_or(&[][..], BackdropPicture::bytes);
    let (file, _) = sealed(&[head.as_slice(), b"\n", values, image].concat());
    Ok(file)
}

/// The copy a file holds, checked like one the server gives; `None` if it is
/// damaged, or breaks a rule.
pub(super) fn decode(file: &[u8]) -> Option<Kept> {
    if file.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let (_, rest) = unsealed(file)?;
    let (head, rest) = line(rest)?;
    let head: Head = serde_json::from_str(head).ok()?;
    let (values, image) = rest.split_at_checked(head.values)?;
    let values = ThemeValues::new(std::str::from_utf8(values).ok()?).ok()?;
    let picture = match head.image {
        CopyImage::Kept(announced) => {
            let picture = BackdropPicture::new(image.into());
            check_file(&picture, &announced).ok()?;
            Some(picture)
        }
        CopyImage::None | CopyImage::Missing(_) | CopyImage::Refused if image.is_empty() => None,
        CopyImage::None | CopyImage::Missing(_) | CopyImage::Refused => return None,
    };
    Some(Kept {
        address: head.address.parse().ok()?,
        copy: ServerCopy::with_image(head.theme, values, head.image).ok()?,
        picture,
    })
}
