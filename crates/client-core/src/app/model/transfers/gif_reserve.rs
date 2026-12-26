//! Whole GIFs of the displayed thread that no longer play: their encoded
//! bytes, so that one seen again is not fetched again. Bounded by the bytes
//! really kept, the one that stopped playing first leaving first; emptied
//! with the thread. Nothing here is decoded.

use std::sync::Arc;

use disvoice_protocol::FileId;

use crate::files::budget::leaving;

/// Bytes kept, all GIFs together.
const BUDGET: usize = 16 * 1024 * 1024;

/// GIFs kept, the one that stopped first at the front.
#[derive(Debug, Clone, Default)]
pub(crate) struct GifReserve(Vec<(FileId, Arc<[u8]>)>);

impl GifReserve {
    /// `file` stopped playing. One larger than the whole budget is not
    /// kept, and sends nothing away.
    pub(super) fn keep(&mut self, file: FileId, bytes: Arc<[u8]>) {
        if bytes.len() > BUDGET {
            return;
        }
        self.0.retain(|(at, _)| *at != file);
        self.0.push((file, bytes));
        let spare = (0..)
            .zip(&self.0)
            .map(|(age, (file, bytes))| (age, *file, bytes.len()))
            .collect();
        let gone = leaving(spare, self.bytes(), BUDGET);
        self.0.retain(|(file, _)| !gone.contains(file));
    }

    /// `file` plays again: its bytes, if kept, leave the reserve.
    pub(super) fn take(&mut self, file: FileId) -> Option<Arc<[u8]>> {
        let at = self.0.iter().position(|(kept, _)| *kept == file)?;
        Some(self.0.remove(at).1)
    }

    /// Only the GIFs still in the thread stay.
    pub(super) fn retain(&mut self, present: impl Fn(FileId) -> bool) {
        self.0.retain(|(file, _)| present(*file));
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Bytes kept.
    pub(crate) fn bytes(&self) -> usize {
        self.0.iter().map(|(_, bytes)| bytes.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1024 * 1024;

    fn id(file: u64) -> FileId {
        FileId::new(file).expect("id")
    }

    fn kept(reserve: &GifReserve) -> Vec<u64> {
        reserve.0.iter().map(|(file, _)| file.get()).collect()
    }

    /// The bytes really kept are counted: the first stopped leave first, as
    /// many as needed and no more.
    #[test]
    fn the_first_stopped_leave_first_within_the_budget() {
        let mut reserve = GifReserve::default();
        for file in 1..=4 {
            reserve.keep(id(file), vec![0; 4 * MIB].into());
        }
        assert_eq!(kept(&reserve), [1, 2, 3, 4], "exactly the budget");
        // 1 plays and stops again: 2 is now the oldest.
        let again = reserve.take(id(1)).expect("kept");
        reserve.keep(id(1), again);
        reserve.keep(id(5), vec![0; 5 * MIB].into());
        assert_eq!(kept(&reserve), [4, 1, 5]);
        assert_eq!(reserve.bytes(), 13 * MIB);
    }

    /// A GIF larger than the budget sends nothing away; the same GIF kept
    /// twice counts once.
    #[test]
    fn a_gif_larger_than_the_reserve_empties_nothing() {
        let mut reserve = GifReserve::default();
        reserve.keep(id(1), vec![0; MIB].into());
        reserve.keep(id(2), vec![0; BUDGET + 1].into());
        reserve.keep(id(1), vec![0; MIB].into());
        assert_eq!(kept(&reserve), [1]);
        reserve.keep(id(3), vec![0; BUDGET].into());
        assert_eq!(kept(&reserve), [3], "as large as the budget: kept alone");
    }
}
