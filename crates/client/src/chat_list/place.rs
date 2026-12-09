//! Haut de lecture du fil quand ses éléments changent (F32, F35) : ce que
//! l'on lit ne bouge pas, sauf un message arrivé sous les yeux.

use disvoice_client_core::app::MessageView;
use gpui::Pixels;

/// Haut de lecture de la liste : un élément, et le décalage dans cet
/// élément.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Top {
    pub(super) item: usize,
    pub(super) offset: Pixels,
}

/// Haut de lecture après le changement `changed` d'une liste passée de
/// `old_count` à `new_count` éléments : le bas si un message est arrivé
/// sous les yeux (`arrived`), sinon [`top_after`].
pub(super) fn next_top(
    before: Top,
    old_count: usize,
    new_count: usize,
    changed: &Changed,
    arrived: bool,
) -> Option<Top> {
    if arrived {
        return Some(Top {
            item: new_count,
            offset: Pixels::ZERO,
        });
    }
    top_after(before, old_count, changed)
}

/// Haut de lecture à reposer après le remplacement des messages `changed`
/// (la ligne de l'historique, élément 0, garde sa place) ; `None` si la
/// liste suivait le bas (`top` après le dernier des `old_count`
/// éléments) : elle continue seule.
pub(super) fn top_after(top: Top, old_count: usize, changed: &Changed) -> Option<Top> {
    if top.item >= old_count {
        return None;
    }
    let (start, old_end, new_end) = (1 + changed.start, 1 + changed.old_end, 1 + changed.new_end);
    let first = Top {
        item: new_end,
        offset: Pixels::ZERO,
    };
    let older_page = changed.start == 0 && changed.old_end == 0 && changed.new_end > 0;
    Some(match top.item {
        // Sur la ligne de l'historique : la page plus ancienne arrive
        // au-dessus du message qu'on lisait, qui reste en haut.
        0 if older_page => first,
        item if item < start => top,
        item if item >= old_end => Top {
            item: item + new_end - old_end,
            ..top
        },
        // Dans la plage remplacée : le même élément s'il existe encore,
        // sinon le suivant.
        item if item < new_end => top,
        _ => first,
    })
}

/// Partie changée entre deux suites de messages : `old[start..old_end]`
/// est devenu `new[start..new_end]`, le début et la fin communs étant
/// gardés.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Changed {
    pub(super) start: usize,
    pub(super) old_end: usize,
    pub(super) new_end: usize,
}

impl Changed {
    pub(super) fn is_empty(&self) -> bool {
        self.start == self.old_end && self.start == self.new_end
    }
}

pub(super) fn changed(old: &[MessageView], new: &[MessageView]) -> Changed {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Changed {
        start,
        old_end: old.len() - tail,
        new_end: new.len() - tail,
    }
}
