//! Pictures kept in memory within a budget of bytes: which ones leave.

/// The spares that leave for `total` bytes to fit in `budget`, the oldest
/// first, no more than needed. Each spare: its age mark (the smaller, the
/// older), its key and its weight; `total` counts what may not leave too.
pub(crate) fn leaving<K: Ord>(
    mut spare: Vec<(u64, K, usize)>,
    total: usize,
    budget: usize,
) -> Vec<K> {
    if total <= budget {
        return Vec::new();
    }
    spare.sort_unstable();
    let mut left = total;
    spare
        .into_iter()
        .map_while(|(_, key, weight)| {
            let leaves = left > budget;
            left -= weight;
            leaves.then_some(key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::leaving;

    #[test]
    fn the_oldest_leave_and_no_more_than_needed() {
        let spare = vec![(3, 'c', 4), (1, 'a', 2), (2, 'b', 3)];
        assert!(leaving(spare.clone(), 9, 9).is_empty());
        assert_eq!(leaving(spare.clone(), 9, 7), ['a']);
        assert_eq!(leaving(spare.clone(), 9, 6), ['a', 'b']);
        // What may not leave weighs 10 alone: every spare does.
        assert_eq!(leaving(spare, 19, 6), ['a', 'b', 'c']);
    }
}
