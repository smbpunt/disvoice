//! The members of the profile picture measure (T114, F300), as in the
//! T100 prototype: 50 members, all online, write the thread in turn; in
//! the `Photos` case each has a picture of 256 px, JPEG and PNG with
//! transparency in turn, served from memory; in the `Initials` case,
//! their witness, none.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{AvatarId, Nickname, OnlineUser, Status, UserId};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::MeasureCase;

/// Members who write the thread in turn.
pub(super) const AUTHORS: u64 = 50;
/// Side of a picture, as the server keeps them (F298).
const SIDE: u32 = 256;

/// Author of message `index` (from 0): bob in the cases of T83, one of
/// the 50 members in turn otherwise.
pub(super) fn author(case: MeasureCase, index: u64) -> (u64, String) {
    match case {
        MeasureCase::Witness | MeasureCase::Pictures | MeasureCase::Gif | MeasureCase::Texts => {
            (2, "bob".to_owned())
        }
        MeasureCase::Initials | MeasureCase::Photos => {
            let member = 2 + index % AUTHORS;
            (member, format!("member{member}"))
        }
    }
}

/// Picture of member `user`, in the `Photos` case only.
pub(super) fn avatar(case: MeasureCase, user: u64) -> Option<AvatarId> {
    match case {
        MeasureCase::Photos => AvatarId::new(format!("m{user}")).ok(),
        MeasureCase::Witness
        | MeasureCase::Pictures
        | MeasureCase::Gif
        | MeasureCase::Texts
        | MeasureCase::Initials => None,
    }
}

/// The online members besides me: the 50 authors, outside the cases of
/// T83.
pub(super) fn members(case: MeasureCase) -> Vec<OnlineUser> {
    let authors = match case {
        MeasureCase::Witness | MeasureCase::Pictures | MeasureCase::Gif | MeasureCase::Texts => 0,
        MeasureCase::Initials | MeasureCase::Photos => AUTHORS,
    };
    (0..authors)
        .filter_map(|index| {
            let (id, nickname) = author(case, index);
            Some(OnlineUser {
                user_id: UserId::new(id).ok()?,
                nickname: Nickname::new(nickname).ok()?,
                standing: crate::state::role::fixtures::standing(Role::Member),
                status: Status::Online,
                avatar: avatar(case, id),
            })
        })
        .collect()
}

/// The pictures of the members, by identifier (as text); slow (encoding): to call
/// off the engine's task.
pub(super) fn make(case: MeasureCase) -> Result<HashMap<String, Arc<[u8]>>, image::ImageError> {
    let mut photos = HashMap::new();
    for index in 0..AUTHORS {
        let (user, _) = author(case, index);
        let Some(id) = avatar(case, user) else {
            continue;
        };
        // JPEG has no transparency: the disc on a black square.
        let picture = if index % 2 == 0 {
            let flat = DynamicImage::ImageRgba8(face(index)).to_rgb8();
            encode(DynamicImage::ImageRgb8(flat), ImageFormat::Jpeg)?
        } else {
            encode(DynamicImage::ImageRgba8(face(index)), ImageFormat::Png)?
        };
        photos.insert(id.as_str().to_owned(), picture);
    }
    Ok(photos)
}

/// A face of its own for each member: a disc on gradients, transparent
/// around it.
fn face(seed: u64) -> RgbaImage {
    let seed = (seed % 251) as u32;
    let centre = SIDE as i64 / 2;
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let (dx, dy) = (i64::from(x) - centre, i64::from(y) - centre);
        let inside = dx * dx + dy * dy < centre * centre;
        let wave = (x.wrapping_mul(5) ^ y.wrapping_mul(11)).wrapping_add(seed * 37);
        Rgba([
            (x * 255 / SIDE) as u8 ^ (wave as u8 & 0x1f),
            (y * 255 / SIDE) as u8,
            (wave >> 2) as u8,
            if inside { 255 } else { 0 },
        ])
    })
}

fn encode(picture: DynamicImage, format: ImageFormat) -> Result<Arc<[u8]>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format)?;
    Ok(Arc::from(bytes.into_inner()))
}

#[cfg(test)]
#[path = "photos/tests.rs"]
mod tests;
