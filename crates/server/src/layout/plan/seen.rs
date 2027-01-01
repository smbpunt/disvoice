//! A change asked by someone who does not see the whole layout (F599): what is
//! hidden from them does not exist, and does not move without them knowing.

use disvoice_protocol::{CategoryId, ChannelId, Position};

use super::{LayoutEdit, LayoutError, position_of, siblings};
use crate::server_info::{Layout, StoredChannel};

impl LayoutEdit {
    /// The same change on the whole `layout`, from what the requester means in
    /// `seen`, the part of it that they see.
    pub(crate) fn on_whole(self, layout: &Layout, seen: &Layout) -> Result<Self, LayoutError> {
        if !self.is_within(seen) {
            return Err(LayoutError::NotFound);
        }
        match self {
            Self::DeleteCategory { category_id } if hides(layout, seen, category_id) => {
                Err(LayoutError::HoldsHidden)
            }
            Self::MoveCategory {
                category_id,
                position,
            } => {
                let others = |layout: &Layout| -> Vec<CategoryId> {
                    let ids = layout.categories.iter().map(|category| category.id);
                    ids.filter(|id| *id != category_id).collect()
                };
                Ok(Self::MoveCategory {
                    category_id,
                    position: place(&others(layout), &others(seen), position),
                })
            }
            Self::MoveChannel {
                channel_id,
                category_id,
                position,
            } => {
                let others = |layout: &Layout| ids(siblings(layout, category_id, Some(channel_id)));
                Ok(Self::MoveChannel {
                    channel_id,
                    category_id,
                    position: place(&others(layout), &others(seen), position),
                })
            }
            other => Ok(other),
        }
    }
}

fn ids(channels: Vec<StoredChannel>) -> Vec<ChannelId> {
    channels.into_iter().map(|channel| channel.id).collect()
}

/// Does the category hold a channel that is not in `seen`?
fn hides(layout: &Layout, seen: &Layout, category: CategoryId) -> bool {
    let held = |layout: &Layout| siblings(layout, Some(category), None).len();
    held(layout) != held(seen)
}

/// Place among `all` of what is put at `target` among those `seen`: before the
/// one that it pushes back, or right after the last.
fn place<T: PartialEq>(all: &[T], seen: &[T], target: Position) -> Position {
    let rank_of = |item: &T| all.iter().position(|known| known == item);
    let pushed = usize::try_from(target.0)
        .ok()
        .and_then(|target| seen.get(target));
    let index = match pushed {
        Some(next) => rank_of(next),
        None => seen.last().and_then(rank_of).map(|last| last + 1),
    };
    position_of(index.unwrap_or(all.len()))
}

#[cfg(test)]
mod tests;
