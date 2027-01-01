//! Order of the elements of a list, changed with a minimum of moves.

use disvoice_protocol::Position;

/// Element that stayed in the same container: candidate not to move.
pub(super) struct Kept<T> {
    pub(super) index: usize,
    pub(super) old_index: usize,
    pub(super) item: T,
}

/// Elements that stayed in their container and must move: all except the
/// longest subsequence already in the right order, for a minimum of
/// moves.
pub(super) fn moved<T>(kept: Vec<Kept<T>>) -> impl Iterator<Item = (usize, T)> {
    let order: Vec<usize> = kept.iter().map(|k| k.old_index).collect();
    let stays = longest_increasing(&order);
    kept.into_iter()
        .zip(stays)
        .filter(|(_, stays)| !stays)
        .map(|(kept, _)| (kept.index, kept.item))
}

/// Marks the elements of a longest increasing subsequence.
fn longest_increasing(values: &[usize]) -> Vec<bool> {
    let mut length = vec![1_usize; values.len()];
    let mut previous = vec![None; values.len()];
    for i in 0..values.len() {
        for j in 0..i {
            if values[j] < values[i] && length[j] + 1 > length[i] {
                length[i] = length[j] + 1;
                previous[i] = Some(j);
            }
        }
    }
    let mut marks = vec![false; values.len()];
    let best = (0..values.len()).max_by_key(|&i| (length[i], std::cmp::Reverse(i)));
    let mut cursor = best;
    while let Some(i) = cursor {
        marks[i] = true;
        cursor = previous[i];
    }
    marks
}

/// Display position of a list index.
pub(super) fn position(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::longest_increasing;

    #[test]
    fn longest_increasing_keeps_the_most_items_in_place() {
        assert_eq!(longest_increasing(&[0, 1, 2]), [true, true, true]);
        assert_eq!(
            longest_increasing(&[1, 0]).iter().filter(|m| **m).count(),
            1
        );
        assert_eq!(longest_increasing(&[3, 0, 1, 2]), [false, true, true, true]);
        assert!(longest_increasing(&[]).is_empty());
    }
}
