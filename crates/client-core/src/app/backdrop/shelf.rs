//! What the interface keeps ready of the backdrops already shown. A texture
//! must be given back once and only once (a second time can free one still in
//! use): what leaves the shelf is handed over by value, to the view that drew
//! it.

/// Values kept by key: those pinned, for good, and the last ones shown.
#[derive(Debug)]
pub struct Shelf<K, V> {
    pinned: Vec<(K, V)>,
    /// The last one shown first.
    shown: Vec<(K, V)>,
    /// Most values in `shown`.
    room: usize,
}

impl<K: PartialEq, V> Shelf<K, V> {
    /// Shelf that keeps the `room` last values shown, one at least.
    pub fn new(room: usize) -> Self {
        Self {
            pinned: Vec::new(),
            shown: Vec::new(),
            room: room.max(1),
        }
    }

    /// Keeps the value of `key` for good, whatever is shown; it is made if it
    /// is not there.
    pub fn pin(&mut self, key: K, make: impl FnOnce(&K) -> V) {
        if self.pinned.iter().any(|(known, _)| *known == key) {
            return;
        }
        let entry = self.take_shown(key, make);
        self.pinned.push(entry);
    }

    /// Entry of `key`, taken from those shown or made.
    fn take_shown(&mut self, key: K, make: impl FnOnce(&K) -> V) -> (K, V) {
        match self.shown.iter().position(|(known, _)| *known == key) {
            Some(place) => self.shown.remove(place),
            None => {
                let value = make(&key);
                (key, value)
            }
        }
    }

    /// `key` is shown: its value is made if it is not there. Returns those
    /// that leave, to be released.
    #[must_use]
    pub fn show(&mut self, key: K, make: impl FnOnce(&K) -> V) -> Vec<V> {
        if self.pinned.iter().any(|(known, _)| *known == key) {
            return Vec::new();
        }
        let entry = self.take_shown(key, make);
        self.shown.insert(0, entry);
        let kept = self.shown.len().min(self.room);
        let left = self.shown.drain(kept..);
        left.map(|(_, value)| value).collect()
    }

    /// Nothing is shown any more: all that is not pinned leaves, to
    /// be released.
    #[must_use]
    pub fn clear(&mut self) -> Vec<V> {
        self.shown.drain(..).map(|(_, value)| value).collect()
    }

    /// Value of `key`.
    pub fn get(&self, key: &K) -> Option<&V> {
        let mut all = self.pinned.iter().chain(&self.shown);
        all.find_map(|(known, value)| (known == key).then_some(value))
    }

    /// Value of `key`, to complete it.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.iter_mut()
            .find_map(|(known, value)| (known == key).then_some(value))
    }

    /// All the values, with their keys.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> {
        let all = self.pinned.iter_mut().chain(&mut self.shown);
        all.map(|(key, value)| (&*key, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 50 changes of theme: each value that leaves does so once, and what
    /// stays never grows.
    #[test]
    fn each_value_leaves_once() {
        let mut shelf = Shelf::new(2);
        shelf.pin("light", |_| 1_000);
        shelf.pin("dark", |_| 1_001);
        let mut made = 0;
        let mut released = Vec::new();
        for theme in ["neon", "red", "lines", "dark", "light"]
            .into_iter()
            .cycle()
            .take(50)
        {
            let left = shelf.show(theme, |_| {
                made += 1;
                made
            });
            released.extend(left);
            assert!(shelf.get(&theme).is_some(), "{theme}");
            assert!(shelf.iter_mut().count() <= 4);
        }
        released.extend(shelf.clear());
        released.sort_unstable();
        assert_eq!(released, (1..=made).collect::<Vec<i32>>());
        assert!(shelf.clear().is_empty(), "nothing leaves twice");
        assert_eq!(shelf.get(&"light"), Some(&1_000));
        assert_eq!(shelf.get(&"dark"), Some(&1_001));
    }

    /// Going back and forth between two themes makes nothing again.
    #[test]
    fn the_last_ones_shown_stay() {
        let mut shelf = Shelf::new(2);
        for theme in ["mine", "server", "mine", "server"] {
            assert!(shelf.show(theme, |theme| theme.len()).is_empty());
        }
        assert_eq!(shelf.show("other", |_| 0), [4], "the oldest leaves");
        assert_eq!(shelf.get(&"server"), Some(&6));
        assert_eq!(shelf.get(&"mine"), None);
    }

    /// Pinned once shown, a value stays all the same.
    #[test]
    fn a_value_shown_then_pinned_stays() {
        let mut shelf = Shelf::new(1);
        assert!(shelf.show("dark", |_| 1).is_empty());
        shelf.pin("dark", |_| 2);
        assert!(shelf.show("neon", |_| 3).is_empty());
        assert_eq!(shelf.show("red", |_| 4), [3]);
        assert_eq!(shelf.get(&"dark"), Some(&1));
        assert_eq!(shelf.iter_mut().count(), 2);
    }

    /// A single place: the former leaves as soon as another comes.
    #[test]
    fn one_alone_is_replaced() {
        let mut shelf = Shelf::new(1);
        assert!(shelf.show(1, |_| 'a').is_empty());
        assert!(shelf.show(1, |_| 'b').is_empty(), "already there");
        assert_eq!(shelf.show(2, |_| 'c'), ['a']);
        if let Some(value) = shelf.get_mut(&2) {
            *value = 'd';
        }
        assert_eq!(shelf.clear(), ['d']);
        assert!(shelf.get(&2).is_none());
    }
}
