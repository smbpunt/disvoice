//! A page of a list whose rows are designated by their value (F584): pure
//! logic, common to the offline members and to the bans.

use disvoice_protocol::{HistoryState, MEMBER_PAGE_SIZE, MemberCount, ValidationError};

/// A page and what is known of the whole list.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Page<T> {
    /// Rows of the page, in order.
    pub(super) rows: Vec<T>,
    /// Rows of the whole list.
    pub(super) total: MemberCount,
    /// Are there rows left after the page?
    pub(super) state: HistoryState,
}

/// The rows of `found`, sorted by their place, that come after `after`, or
/// the first ones. That row may have left or moved since: the next ones are
/// neither skipped nor given twice.
pub(super) fn page<T, C: Ord>(
    mut found: Vec<T>,
    place: impl Fn(&T) -> C,
    after: Option<C>,
) -> Result<Page<T>, ValidationError> {
    let total = MemberCount::new(found.len() as u64)?;
    if let Some(after) = after {
        found.retain(|row| place(row) > after);
    }
    found.sort_by_key(place);
    let state = if found.len() > MEMBER_PAGE_SIZE {
        HistoryState::More
    } else {
        HistoryState::Complete
    };
    found.truncate(MEMBER_PAGE_SIZE);
    Ok(Page {
        rows: found,
        total,
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(range: std::ops::Range<u32>) -> Vec<u32> {
        range.rev().collect()
    }

    fn read(found: Vec<u32>, after: Option<u32>) -> (Vec<u32>, u64, HistoryState) {
        let page = page(found, |row| *row, after).unwrap();
        (page.rows, page.total.get(), page.state)
    }

    #[test]
    fn pages_follow_each_other_until_the_last_one() {
        let (first, total, state) = read(numbers(0..120), None);
        assert_eq!(first, (0..50).collect::<Vec<_>>());
        assert_eq!((total, state), (120, HistoryState::More));
        let (second, _, state) = read(numbers(0..120), Some(49));
        assert_eq!((second.len(), state), (50, HistoryState::More));
        let (last, total, state) = read(numbers(0..120), Some(99));
        assert_eq!(last, (100..120).collect::<Vec<_>>());
        assert_eq!((total, state), (120, HistoryState::Complete));
        assert_eq!(read(Vec::new(), None).2, HistoryState::Complete);
    }

    #[test]
    fn a_page_exactly_full_is_the_last_one() {
        assert_eq!(read(numbers(0..50), None).2, HistoryState::Complete);
        assert_eq!(read(numbers(0..51), None).2, HistoryState::More);
    }

    /// The row of the cursor may be gone: the page starts after its place.
    #[test]
    fn a_row_gone_makes_no_other_be_skipped() {
        let mut left = numbers(0..60);
        left.retain(|row| ![10, 49].contains(row));
        let (rows, total, _) = read(left, Some(49));
        assert_eq!(rows, (50..60).collect::<Vec<_>>());
        assert_eq!(total, 58);
    }
}
