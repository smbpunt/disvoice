//! Profile, pure logic (F294, F295, F297, F298): a typed link turned into
//! a site and an account name, the address of a link, and the preparation
//! of a profile picture. No network, no interface.

mod link;
mod photo;

pub(crate) use link::{LinkRefusal, SITES, add_link, link_address, parse_link};
pub(crate) use photo::{PhotoRefusal, PreparedPhoto, read_photo};
