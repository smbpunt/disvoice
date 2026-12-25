//! Whose turn it is in the line of the transfers: the places of a server,
//! and those its profile pictures may take.

use super::transfer_orders::Order;
use crate::app::model::transfers::TransferKey;
use crate::servers::ServerId;

/// Transfers at once per server, as the server allows.
const PER_SERVER: usize = 4;

/// Profile pictures fetched at once per server: one place always stays free
/// for the files and the GIFs (F300).
const PHOTOS_ALONE: usize = 3;

/// The same while something else waits: half of the places each.
const PHOTOS_SHARED: usize = 2;

/// Index in `waiting` of the first transfer whose server has a free place,
/// `running` being the transfers in progress. A profile picture also needs
/// one of the places left to them.
pub(super) fn next_turn<'a>(
    waiting: impl Iterator<Item = &'a Order> + Clone,
    running: impl Iterator<Item = (ServerId, &'a TransferKey)> + Clone,
) -> Option<usize> {
    waiting.clone().position(|order| {
        let server = order.server();
        let here = running.clone().filter(|(at, _)| *at == server);
        if here.clone().count() >= PER_SERVER {
            return false;
        }
        if !is_photo(order) {
            return true;
        }
        let others_wait = waiting
            .clone()
            .any(|other| other.server() == server && !is_photo(other));
        let places = if others_wait {
            PHOTOS_SHARED
        } else {
            PHOTOS_ALONE
        };
        here.filter(|(_, key)| is_photo_key(key)).count() < places
    })
}

fn is_photo(order: &Order) -> bool {
    match order {
        Order::Photo(..) => true,
        Order::Upload(_)
        | Order::Download(_)
        | Order::Fetch(_)
        | Order::Gif(_)
        | Order::Theme(_) => false,
    }
}

fn is_photo_key(key: &TransferKey) -> bool {
    match key {
        TransferKey::Photo(..) => true,
        TransferKey::Upload(..)
        | TransferKey::Download(..)
        | TransferKey::Fetch(..)
        | TransferKey::Gif(..)
        | TransferKey::Theme(..) => false,
    }
}
