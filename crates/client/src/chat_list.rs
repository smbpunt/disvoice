//! Liste virtualisée du fil des messages (piste retenue par T56) : GPUI ne
//! dessine que les messages visibles et garde la hauteur des autres. Ce
//! module tient le nombre d'éléments de la liste à jour avec les messages
//! publiés par le modèle, fait remesurer ceux qui ont changé, et garde le
//! comportement du fil de la V1.4 : un autre canal s'ouvre en bas, un
//! message qui arrive fait défiler seulement si l'on était en bas (F35),
//! un message affiché qui change (bascule de la mise en forme, message
//! modifié, spoiler révélé) ou une page plus ancienne (F32) ne déplace pas
//! ce que l'on lit. GPUI ramène le haut de lecture au début d'une plage
//! remplacée : il est relu avant et reposé après ([`top_after`]).

use std::sync::Arc;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{AppView, ChannelId, HistoryView, MainView, MessageView};
use gpui::{ListAlignment, ListOffset, ListState, Pixels, px};

/// Distance au bas du fil, en points, sous laquelle un nouveau message le
/// fait défiler.
const FOLLOW_MARGIN: f32 = 48.;

/// Hauteur dessinée au-delà de la partie visible, en points : les messages
/// voisins sont prêts avant d'apparaître.
const OVERDRAW: f32 = 600.;

/// Fil affiché : serveur, canal, ligne de l'historique et messages.
struct Shown {
    server: ServerId,
    channel: ChannelId,
    history: HistoryView,
    messages: Arc<[MessageView]>,
}

/// Liste du fil et ce qu'elle montre. Élément 0 : la ligne de
/// l'historique ; élément `i + 1` : le message `i`.
pub(crate) struct ChatList {
    state: ListState,
    shown: Option<Shown>,
}

impl ChatList {
    pub(crate) fn new() -> Self {
        Self {
            state: ListState::new(0, ListAlignment::Bottom, px(OVERDRAW)),
            shown: None,
        }
    }

    /// État de la liste, donné à l'élément `list` du chat.
    pub(crate) fn state(&self) -> &ListState {
        &self.state
    }

    /// Suit l'écran publié par le modèle.
    pub(crate) fn follow(&mut self, view: &AppView) {
        let next = shown(view);
        match (&self.shown, &next) {
            (Some(old), Some(new)) if (old.server, old.channel) == (new.server, new.channel) => {
                self.update(old, new);
            }
            // Autre canal (ou retour au chat) : la liste repart du bas.
            (_, Some(new)) => self.state.reset(1 + new.messages.len()),
            (_, None) => {}
        }
        self.shown = next;
    }

    /// Même canal : seuls les éléments changés sont remplacés, et la liste
    /// suit un message arrivé si l'on était en bas.
    fn update(&self, old: &Shown, new: &Shown) {
        let changed = changed(&old.messages, &new.messages);
        let history = old.history != new.history;
        if changed.is_empty() && !history {
            return;
        }
        let near_bottom = self.near_bottom();
        let old_count = self.state.item_count();
        let before = self.state.logical_scroll_top();
        if history {
            self.state.splice(0..1, 1);
        }
        if !changed.is_empty() {
            let Changed {
                start,
                old_end,
                new_end,
            } = changed;
            self.state.splice(1 + start..1 + old_end, new_end - start);
        }
        let last = |messages: &[MessageView]| messages.last().map(|message| message.id);
        let top = if near_bottom && last(&new.messages) != last(&old.messages) {
            // Message arrivé, on était en bas : on y va.
            Some(Top {
                item: self.state.item_count(),
                offset: Pixels::ZERO,
            })
        } else {
            let before = Top {
                item: before.item_ix,
                offset: before.offset_in_item,
            };
            top_after(before, old_count, &changed)
        };
        if let Some(Top { item, offset }) = top {
            self.state.scroll_to(ListOffset {
                item_ix: item,
                offset_in_item: offset,
            });
        }
    }

    /// Le fil est-il en bas, à la marge près ?
    fn near_bottom(&self) -> bool {
        let max = self.state.max_offset_for_scrollbar().height;
        let offset = self.state.scroll_px_offset_for_scrollbar().y;
        max + offset <= px(FOLLOW_MARGIN)
    }
}

/// Fil du chat affiché, s'il y en a un.
fn shown(view: &AppView) -> Option<Shown> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let chat = server.chat()?;
    Some(Shown {
        server: server.id,
        channel: chat.id,
        history: chat.history,
        messages: Arc::clone(&chat.messages),
    })
}

/// Haut de lecture de la liste : un élément, et le décalage dans cet
/// élément.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Top {
    item: usize,
    offset: Pixels,
}

/// Haut de lecture à reposer après le remplacement des messages `changed`
/// (la ligne de l'historique, élément 0, garde sa place) ; `None` si la
/// liste suivait le bas (`top` après le dernier des `old_count`
/// éléments) : elle continue seule.
fn top_after(top: Top, old_count: usize, changed: &Changed) -> Option<Top> {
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
struct Changed {
    start: usize,
    old_end: usize,
    new_end: usize,
}

impl Changed {
    fn is_empty(&self) -> bool {
        self.start == self.old_end && self.start == self.new_end
    }
}

fn changed(old: &[MessageView], new: &[MessageView]) -> Changed {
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

#[cfg(test)]
mod tests {
    use disvoice_client_core::app::{MessageId, RichText};

    use super::*;

    fn message(id: u64, body: &str) -> MessageView {
        MessageView {
            id: MessageId::new(id).unwrap(),
            author: String::new(),
            time: String::new(),
            body: body.to_owned(),
            text: RichText::default(),
            mentions_me: false,
            edited: false,
            own: false,
            can_edit: false,
            can_delete: false,
            editing: false,
        }
    }

    fn top(item: usize, offset: f32) -> Top {
        Top {
            item,
            offset: px(offset),
        }
    }

    /// Bascule de la mise en forme : tous les messages changent, à nombre
    /// égal ; la lecture ne bouge pas.
    #[test]
    fn a_formatting_switch_keeps_the_reading_place() {
        let all = range(0, 20, 20);
        assert_eq!(top_after(top(6, 30.), 21, &all), Some(top(6, 30.)));
        assert_eq!(top_after(top(0, 12.), 21, &all), Some(top(0, 12.)));
    }

    /// Le message du haut, à moitié défilé, est modifié (ou un spoiler y
    /// est révélé) : il reste en haut, au même décalage.
    #[test]
    fn an_edited_top_message_keeps_the_reading_place() {
        // Message 2 = élément 3.
        assert_eq!(
            top_after(top(3, 40.), 11, &range(2, 3, 3)),
            Some(top(3, 40.))
        );
        // Un message plus haut supprimé : la lecture remonte d'un élément.
        assert_eq!(
            top_after(top(5, 40.), 11, &range(1, 2, 1)),
            Some(top(4, 40.))
        );
        // Le message du haut supprimé : le suivant prend sa place.
        assert_eq!(
            top_after(top(3, 40.), 11, &range(2, 3, 2)),
            Some(top(3, 0.))
        );
    }

    /// En bas, la liste suit le bas : rien à reposer.
    #[test]
    fn at_the_bottom_the_list_stays_at_the_bottom() {
        assert_eq!(top_after(top(11, 0.), 11, &range(10, 10, 11)), None);
        assert_eq!(top_after(top(11, 0.), 11, &range(0, 10, 10)), None);
    }

    /// F32 : une page plus ancienne ne déplace pas ce qu'on lit, que le
    /// haut soit sur un message ou sur la ligne « Charger plus ancien ».
    #[test]
    fn an_older_page_keeps_the_reading_place() {
        let older = range(0, 0, 50);
        assert_eq!(top_after(top(4, 25.), 11, &older), Some(top(54, 25.)));
        assert_eq!(top_after(top(0, 8.), 11, &older), Some(top(51, 0.)));
    }

    fn range(start: usize, old_end: usize, new_end: usize) -> Changed {
        Changed {
            start,
            old_end,
            new_end,
        }
    }

    /// Message reçu, page plus ancienne, message modifié, message supprimé :
    /// seul ce qui change est remesuré.
    #[test]
    fn only_changed_messages_are_replaced() {
        let base = [message(1, "a"), message(2, "b"), message(3, "c")];
        let mut appended = base.to_vec();
        appended.push(message(4, "d"));
        assert_eq!(changed(&base, &appended), range(3, 3, 4));
        let mut older = vec![message(9, "z")];
        older.extend(base.iter().cloned());
        assert_eq!(changed(&base, &older), range(0, 0, 1));
        let edited = [message(1, "a"), message(2, "B"), message(3, "c")];
        assert_eq!(changed(&base, &edited), range(1, 2, 2));
        let deleted = [message(1, "a"), message(3, "c")];
        assert_eq!(changed(&base, &deleted), range(1, 2, 1));
        assert!(changed(&base, &base).is_empty());
        assert!(changed(&[], &[]).is_empty());
    }
}
