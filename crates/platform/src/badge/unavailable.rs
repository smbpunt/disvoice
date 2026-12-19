//! No badge.

use disvoice_client_core::desktop::{AppBadge, Badge};

pub(super) struct Unavailable;

impl AppBadge for Unavailable {
    fn show(&mut self, _badge: Badge) {}
}
