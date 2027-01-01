//! Pages of a list already read, put end to end: no row twice, and the place
//! where the next page starts.

use disvoice_protocol::{
    Ban, BanCursor, HistoryState, OfflineCursor, OfflineMember, PublicKey, UserId,
};

/// A row of a list read page after page.
pub(crate) trait Listed {
    /// Its place in the list, given back to ask what follows.
    type Cursor;
    /// What names it, wherever it is in the list.
    type Id: PartialEq;

    fn place(&self) -> Self::Cursor;
    fn id(&self) -> Self::Id;
}

impl Listed for OfflineMember {
    type Cursor = OfflineCursor;
    type Id = UserId;

    fn place(&self) -> OfflineCursor {
        self.cursor()
    }

    fn id(&self) -> UserId {
        self.user_id
    }
}

impl Listed for Ban {
    type Cursor = BanCursor;
    type Id = PublicKey;

    fn place(&self) -> BanCursor {
        self.cursor()
    }

    fn id(&self) -> PublicKey {
        self.public_key
    }
}

/// A page, as the server answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Page<R> {
    pub(crate) rows: Vec<R>,
    pub(crate) total: u64,
    pub(crate) state: HistoryState,
}

/// The pages read so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pages<R> {
    rows: Vec<R>,
    /// Rows of the whole list when its first page was read.
    total: u64,
    state: HistoryState,
    count: u32,
}

impl<R> Default for Pages<R> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            total: 0,
            state: HistoryState::More,
            count: 0,
        }
    }
}

impl<R: Listed> Pages<R> {
    pub(crate) fn rows(&self) -> &[R] {
        &self.rows
    }

    pub(crate) fn rows_mut(&mut self) -> &mut [R] {
        &mut self.rows
    }

    /// Rows of the whole list, as its first page said: the rows at hand were
    /// counted there.
    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    /// Pages read.
    pub(super) fn count(&self) -> u32 {
        self.count
    }

    /// Is there a page after those?
    pub(crate) fn more(&self) -> bool {
        self.state == HistoryState::More
    }

    /// Where the next page starts; `None`: from the top.
    pub(super) fn end(&self) -> Option<R::Cursor> {
        self.rows.last().map(Listed::place)
    }

    /// The row that `named` names is no longer of this list: it goes, and the
    /// number with it. Nothing before the first page.
    pub(super) fn leaves(&mut self, named: &R::Id) {
        if self.count > 0 {
            self.rows.retain(|row| row.id() != *named);
            self.total = self.total.saturating_sub(1);
        }
    }

    /// A row is now of this list: at its place, if that is among the pages
    /// read, and counted.
    pub(super) fn enters(&mut self, row: R)
    where
        R::Cursor: Ord,
    {
        if self.count == 0 {
            return;
        }
        self.total += 1;
        let place = row.place();
        let at = self.rows.partition_point(|known| known.place() < place);
        if at < self.rows.len() || !self.more() {
            self.rows.insert(at, row);
        }
    }

    /// The page after those. A row that moved in the meantime is only where
    /// it is now.
    pub(super) fn push(&mut self, page: Page<R>) {
        self.rows
            .retain(|row| page.rows.iter().all(|new| new.id() != row.id()));
        if self.count == 0 {
            self.total = page.total;
        }
        self.rows.extend(page.rows);
        self.state = page.state;
        self.count += 1;
    }
}
