//! What a picture cache keeps, as a rule without a window (T75, fallback
//! 1, retained): an entry lives as long as a frame asks for it; one that
//! the previous frame did not ask for leaves at the start of the next
//! frame. With a virtualised thread, that keeps the pictures of the rows
//! it rendered last: the visible ones, and those of its overdraw only
//! when it lays them out.
//!
//! The frames are counted by the view that owns the cache, at the start
//! of each of its draws, not when a picture is asked for: otherwise
//! everything would stay once nothing is asked any more. What leaves is
//! handed back once, by value, for the view to release during a draw;
//! a value replaced (the next frame of a GIF) leaves the same way.
//!
//! While a page covers the thread, its rows are not rendered: what their
//! last frame asked for is held until they are rendered again.

use std::collections::HashMap;
use std::hash::Hash;

/// Entries of a picture cache, with the frame that last asked for each.
#[derive(Debug)]
pub struct Retention<K, V> {
    frame: u64,
    /// Last frame before the covered ones: what it asked for stays.
    held: Option<u64>,
    entries: HashMap<K, (V, u64)>,
    /// Values out of the cache, waiting to be released.
    retired: Vec<V>,
}

impl<K, V> Default for Retention<K, V> {
    fn default() -> Self {
        Self {
            frame: 0,
            held: None,
            entries: HashMap::new(),
            retired: Vec::new(),
        }
    }
}

impl<K: Eq + Hash, V> Retention<K, V> {
    /// A new frame begins: what the previous one did not ask for leaves.
    /// Returns every value to release now, each exactly once.
    /// After covered frames, what they held has this one to be asked for.
    pub fn begin_frame(&mut self) -> Vec<V> {
        let released = self.advance();
        self.held = None;
        released
    }

    /// A new frame begins under a page that covers the usual ones: what the
    /// last of them asked for is held, the rest leaves as ever.
    pub fn begin_covered_frame(&mut self) -> Vec<V> {
        self.held.get_or_insert(self.frame);
        self.advance()
    }

    fn advance(&mut self) -> Vec<V> {
        self.frame += 1;
        let (kept_from, held) = (self.frame - 1, self.held);
        let stale = self
            .entries
            .extract_if(|_, (_, used)| *used < kept_from && Some(*used) != held);
        self.retired.extend(stale.map(|(_, (value, _))| value));
        std::mem::take(&mut self.retired)
    }

    /// Entry asked for by the current frame; it stays one frame more.
    pub fn touch(&mut self, key: &K) -> Option<&mut V> {
        let (frame, held) = (self.frame, self.held);
        self.entries.get_mut(key).map(|(value, used)| {
            if Some(*used) != held {
                *used = frame;
            }
            value
        })
    }

    /// Entry, read only, without counting it as asked for.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|(value, _)| value)
    }

    /// Entry, without counting it as asked for (a decode that ends).
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.entries.get_mut(key).map(|(value, _)| value)
    }

    /// New entry, asked for by the current frame; one it replaces leaves.
    pub fn insert(&mut self, key: K, value: V) {
        if let Some((old, _)) = self.entries.insert(key, (value, self.frame)) {
            self.retired.push(old);
        }
    }

    /// A value taken out of an entry (the frame of a GIF it replaces)
    /// leaves with the next frame.
    pub fn retire(&mut self, value: V) {
        self.retired.push(value);
    }

    /// Does an entry wait for the next frame to leave? The view then asks
    /// for one more frame.
    pub fn has_stale(&self) -> bool {
        let stale = |used: u64| used < self.frame && Some(used) != self.held;
        !self.retired.is_empty() || self.entries.values().any(|(_, used)| stale(*used))
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Everything, for the release of the view.
    pub fn drain(&mut self) -> Vec<V> {
        let mut all: Vec<V> = std::mem::take(&mut self.retired);
        all.extend(self.entries.drain().map(|(_, (value, _))| value));
        all
    }
}

#[cfg(test)]
#[path = "retention_tests.rs"]
mod tests;
