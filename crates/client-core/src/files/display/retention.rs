//! What a picture cache keeps, as a rule without a window (T75, fallback
//! 1, retained): an entry lives as long as a frame asks for it; one that
//! the previous frame did not ask for leaves at the start of the next
//! frame. With a virtualised thread, that keeps the pictures of the rows
//! it rendered last: the visible ones, and those of its overdraw only
//! when it lays them out.
//!
//! The window is made of panels drawn apart: each is a holder, with frames
//! of its own, and an entry leaves once no holder has it any more. A panel
//! GPUI replays from its last draw asks for nothing, and loses nothing.
//!
//! The frames are counted by the panel, at the start of each of its draws,
//! not when a picture is asked for: otherwise everything would stay once
//! nothing is asked any more. What leaves is handed back once, by value,
//! to be released during a draw; a value replaced (the next frame of a GIF)
//! leaves the same way.

use std::collections::HashMap;
use std::hash::Hash;

/// A value, and the last frame of each holder that asked for it.
#[derive(Debug)]
struct Entry<V, H> {
    value: V,
    asked: Vec<(H, u64)>,
}

impl<V, H: Copy + Eq> Entry<V, H> {
    fn ask(&mut self, holder: H, frame: u64) {
        match self.asked.iter_mut().find(|(who, _)| *who == holder) {
            Some((_, last)) => *last = frame,
            None => self.asked.push((holder, frame)),
        }
    }
}

/// Entries of a picture cache, with the frames that last asked for each.
#[derive(Debug)]
pub struct Retention<K, V, H> {
    /// Current frame of each holder.
    frames: HashMap<H, u64>,
    entries: HashMap<K, Entry<V, H>>,
    /// Values out of the cache, waiting to be released.
    retired: Vec<V>,
}

impl<K, V, H> Default for Retention<K, V, H> {
    fn default() -> Self {
        Self {
            frames: HashMap::new(),
            entries: HashMap::new(),
            retired: Vec::new(),
        }
    }
}

impl<K: Eq + Hash, V, H: Copy + Eq + Hash> Retention<K, V, H> {
    /// A new frame of `holder` begins: it loses what its previous one did not
    /// ask for. Returns every value to release now, each exactly once.
    pub fn begin_frame(&mut self, holder: H) -> Vec<V> {
        let frame = self.frames.entry(holder).or_default();
        *frame += 1;
        let kept_from = *frame - 1;
        self.lose(|who, asked| who == holder && asked < kept_from)
    }

    /// `holder` is no longer on screen: it loses everything. Returns every
    /// value to release now, each exactly once.
    pub fn leave(&mut self, holder: H) -> Vec<V> {
        self.frames.remove(&holder);
        self.lose(|who, _| who == holder)
    }

    /// Drops the holders `lost` designates; an entry without any leaves.
    fn lose(&mut self, lost: impl Fn(H, u64) -> bool) -> Vec<V> {
        let gone = self.entries.extract_if(|_, entry| {
            entry.asked.retain(|(who, asked)| !lost(*who, *asked));
            entry.asked.is_empty()
        });
        self.retired.extend(gone.map(|(_, entry)| entry.value));
        std::mem::take(&mut self.retired)
    }

    fn frame(&self, holder: H) -> u64 {
        self.frames.get(&holder).copied().unwrap_or_default()
    }

    /// Entry asked for by the current frame of `holder`; it stays one frame
    /// more.
    pub fn touch(&mut self, key: &K, holder: H) -> Option<&mut V> {
        let frame = self.frame(holder);
        let entry = self.entries.get_mut(key)?;
        entry.ask(holder, frame);
        Some(&mut entry.value)
    }

    /// Entry, read only, without counting it as asked for.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|entry| &entry.value)
    }

    /// Entry, without counting it as asked for (a decode that ends).
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.entries.get_mut(key).map(|entry| &mut entry.value)
    }

    /// Those that have the entry: they draw it.
    pub fn holders(&self, key: &K) -> impl Iterator<Item = H> + use<K, V, H> {
        let entry = self.entries.get(key);
        let asked = entry
            .map(|entry| entry.asked.as_slice())
            .unwrap_or_default();
        let holders: Vec<H> = asked.iter().map(|(who, _)| *who).collect();
        holders.into_iter()
    }

    /// New entry, asked for by the current frame of `holder`; one it replaces
    /// leaves.
    pub fn insert(&mut self, key: K, value: V, holder: H) {
        let asked = vec![(holder, self.frame(holder))];
        if let Some(old) = self.entries.insert(key, Entry { value, asked }) {
            self.retired.push(old.value);
        }
    }

    /// A value taken out of an entry (the frame of a GIF it replaces)
    /// leaves with the next frame of any holder.
    pub fn retire(&mut self, value: V) {
        self.retired.push(value);
    }

    /// Does an entry wait for the next frame of `holder` to leave? It then
    /// asks for one more frame.
    pub fn has_stale(&self, holder: H) -> bool {
        let frame = self.frame(holder);
        let mut asked = self.entries.values().flat_map(|entry| &entry.asked);
        asked.any(|(who, asked)| *who == holder && *asked < frame)
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Everything, for the release of the window.
    pub fn drain(&mut self) -> Vec<V> {
        let mut all: Vec<V> = std::mem::take(&mut self.retired);
        all.extend(self.entries.drain().map(|(_, entry)| entry.value));
        all
    }
}

#[cfg(test)]
#[path = "retention_tests.rs"]
mod tests;
