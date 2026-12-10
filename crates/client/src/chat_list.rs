//! Liste virtualisée du fil des messages (piste retenue par T56) : GPUI ne
//! dessine que les messages visibles et garde la hauteur des autres. Ce
//! module tient le nombre d'éléments de la liste à jour avec les messages
//! publiés par le modèle, fait remesurer ceux qui ont changé, et garde le
//! comportement du fil de la V1.4 : un autre canal s'ouvre en bas, un
//! message qui arrive fait défiler seulement si l'on était en bas (F35),
//! un message affiché qui change (bascule de la mise en forme, message
//! modifié, spoiler révélé) ou une page plus ancienne ou plus récente
//! (F32) ne déplace pas ce que l'on lit. GPUI ramène le haut de lecture au
//! début d'une plage remplacée : il est relu avant et reposé après
//! ([`place::top_after`]).
//!
//! Le défilement décidé par le modèle (saut à un message, retour en bas,
//! début d'une page plus récente, F214) est appliqué une fois par numéro.
//! La liste ne décide pas où est le fil : elle rapporte au modèle ce
//! qu'elle mesure, rattaché au dernier défilement appliqué, après chaque
//! défilement posé et quand l'utilisateur arrive en bas ou le quitte.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppView, ChannelId, HistoryView, Intent, MainView, MessageMenuIntent, MessageView, Reading,
    ScrollOrder, ScrollReport, ScrollTo,
};
use gpui::{ListAlignment, ListOffset, ListState, Pixels, Point, px};

use crate::intents::Intents;
use crate::views::message_actions::MenuAnchor;
use place::{Changed, Top, changed, next_top};

mod place;

/// Distance au bas du fil, en points, sous laquelle un nouveau message le
/// fait défiler et le fil compte comme en bas (F35).
const FOLLOW_MARGIN: f32 = 48.;

/// Hauteur dessinée au-delà de la partie visible, en points : les messages
/// voisins sont prêts avant d'apparaître.
const OVERDRAW: f32 = 600.;

/// Fil affiché : serveur, canal, lignes du haut et du bas, messages.
struct Shown {
    server: ServerId,
    channel: ChannelId,
    history: HistoryView,
    newer: HistoryView,
    messages: Arc<[MessageView]>,
    scroll: Option<ScrollOrder>,
}

/// Ce que la liste a dit au modèle : le dernier défilement demandé
/// qu'elle a appliqué, la dernière place rapportée, et de quoi savoir si
/// la place mesurée correspond à la liste dessinée.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Reported {
    applied: Option<u64>,
    sent: Option<Reading>,
    /// Numéro de la liste, changé à chaque remise à zéro, remplacement
    /// d'éléments ou défilement posé : ses éléments ne sont mesurés qu'au
    /// dessin suivant.
    generation: u64,
    /// Numéro de la liste au dernier dessin.
    drawn: u64,
}

/// Ce qui déclenche un rapport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// Défilement de l'utilisateur.
    User,
    /// Image suivant le dessin de la liste de ce numéro, après une remise
    /// à zéro ou un défilement posé.
    Frame(u64),
}

/// Ce que `follow` a fait à la liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Nothing,
    /// Éléments remplacés, haut de lecture inchangé.
    Replaced,
    /// Éléments remplacés et haut de lecture reposé.
    Moved,
}

/// Liste du fil et ce qu'elle montre. Élément 0 : la ligne de
/// l'historique ; élément `i + 1` : le message `i` ; dernier élément : la
/// ligne des messages suivants (vide aux derniers messages).
pub(crate) struct ChatList {
    state: ListState,
    shown: Option<Shown>,
    reported: Rc<Cell<Reported>>,
    intents: Intents,
    /// La liste vient d'être remise à zéro ou défilée sans l'utilisateur :
    /// sa place réelle se rapporte après le prochain dessin (un message
    /// proche du bas ne peut pas monter tout en haut).
    recheck: bool,
    /// Point where the open menu of a message is drawn (F226).
    menu: MenuAnchor,
    /// Scroll offset of the thread while a message has its menu open: the
    /// user moving the thread away from it closes the menu, which stays
    /// where it was opened (F226). `None` without an open menu.
    menu_at: Rc<Cell<Option<Point<Pixels>>>>,
}

impl ChatList {
    /// Liste qui rapporte au modèle, par `intents`, la place du fil.
    pub(crate) fn new(intents: Intents) -> Self {
        let state = ListState::new(0, ListAlignment::Bottom, px(OVERDRAW));
        let reported = Rc::new(Cell::new(Reported::default()));
        let menu_at = Rc::new(Cell::new(None));
        let (list, known, sender) = (state.clone(), Rc::clone(&reported), intents.clone());
        let at = Rc::clone(&menu_at);
        // Appelé pendant le défilement, liste empruntée : la place est lue
        // juste après.
        state.set_scroll_handler(move |_, _, cx| {
            let (list, known, sender) = (list.clone(), Rc::clone(&known), sender.clone());
            let at = Rc::clone(&at);
            cx.defer(move |_| {
                close_menu_if_moved(&list, &at, &sender);
                report(&list, &known, &sender, Trigger::User);
            });
        });
        Self {
            state,
            shown: None,
            reported,
            intents,
            recheck: false,
            menu: MenuAnchor::default(),
            menu_at,
        }
    }

    /// Appelé à chaque dessin : la liste de ce numéro est mise en page dans
    /// cette image. Après une remise à zéro ou un défilement posé, rapporte
    /// la place du fil à l'image suivante, sans en demander une ; rien si
    /// la liste a changé entre-temps (elle sera rapportée après son propre
    /// dessin).
    pub(crate) fn recheck_after_frame(&mut self, window: &gpui::Window) {
        let mut reported = self.reported.get();
        reported.drawn = reported.generation;
        self.reported.set(reported);
        if !std::mem::take(&mut self.recheck) {
            return;
        }
        let (list, known, sender) = (
            self.state.clone(),
            Rc::clone(&self.reported),
            self.intents.clone(),
        );
        let drawn = reported.drawn;
        window.on_next_frame(move |_, _| report(&list, &known, &sender, Trigger::Frame(drawn)));
    }

    /// Les éléments ou le haut de lecture viennent de changer : la place
    /// mesurée ne vaut plus avant le prochain dessin.
    fn touch(&self) {
        let mut reported = self.reported.get();
        reported.generation += 1;
        self.reported.set(reported);
    }

    /// État de la liste, donné à l'élément `list` du chat.
    pub(crate) fn state(&self) -> &ListState {
        &self.state
    }

    /// Point where the open menu of a message is drawn (F226).
    pub(crate) fn menu_anchor(&self) -> &MenuAnchor {
        &self.menu
    }

    /// Suit l'écran publié par le modèle.
    pub(crate) fn follow(&mut self, view: &AppView) {
        let next = shown(view);
        match (&self.shown, &next) {
            (Some(old), Some(new)) if (old.server, old.channel) == (new.server, new.channel) => {
                let change = self.update(old, new);
                if change != Change::Nothing {
                    self.touch();
                }
                self.recheck |= change == Change::Moved;
            }
            // Autre canal (ou retour au chat) : la liste repart du bas.
            (_, Some(new)) => {
                self.state.reset(2 + new.messages.len());
                self.touch();
                self.recheck = true;
            }
            (_, None) => {}
        }
        if let Some(new) = &next {
            self.apply_order(new);
        }
        let menu_open = next
            .as_ref()
            .is_some_and(|new| new.messages.iter().any(MessageView::menu_open));
        self.menu_at
            .set(menu_open.then(|| self.state.scroll_px_offset_for_scrollbar()));
        self.shown = next;
    }

    /// Défilement demandé par le modèle, s'il est nouveau.
    fn apply_order(&mut self, new: &Shown) {
        let Some(order) = new.scroll else {
            return;
        };
        let mut reported = self.reported.get();
        let found = target(&new.messages, order, reported.applied);
        if reported.applied == Some(order.serial) {
            return;
        }
        reported.applied = Some(order.serial);
        reported.generation += 1;
        self.reported.set(reported);
        self.recheck = true;
        let item = match found {
            Some(Target::Bottom) => self.state.item_count(),
            Some(Target::Item(item)) => item,
            None => return,
        };
        self.state.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: Pixels::ZERO,
        });
    }

    /// Même canal : seuls les éléments changés sont remplacés, et la liste
    /// suit un message arrivé si l'on était en bas.
    fn update(&self, old: &Shown, new: &Shown) -> Change {
        let changed = changed(&old.messages, &new.messages);
        let history = old.history != new.history;
        let newer = old.newer != new.newer;
        if changed.is_empty() && !history && !newer {
            return Change::Nothing;
        }
        let near_bottom = near_bottom(&self.state);
        let old_count = self.state.item_count();
        let before = self.state.logical_scroll_top();
        // Le bas d'abord : les indices des messages n'en dépendent pas.
        if newer {
            let last = 1 + old.messages.len();
            self.state.splice(last..last + 1, 1);
        }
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
        // Seul un message arrivé aux derniers messages fait suivre le bas ;
        // une page plus récente (F214) est placée par le modèle.
        let live = old.newer == HistoryView::Complete && !newer;
        let arrived = live && near_bottom && last(&new.messages) != last(&old.messages);
        let before = Top {
            item: before.item_ix,
            offset: before.offset_in_item,
        };
        let count = self.state.item_count();
        let Some(Top { item, offset }) = next_top(before, old_count, count, &changed, arrived)
        else {
            return Change::Replaced;
        };
        self.state.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: offset,
        });
        Change::Moved
    }
}

/// Le fil est-il en bas, à la marge près ?
fn near_bottom(state: &ListState) -> bool {
    let max = state.max_offset_for_scrollbar().height;
    let offset = state.scroll_px_offset_for_scrollbar().y;
    max + offset <= px(FOLLOW_MARGIN)
}

/// A wheel event over the thread: the open menu closes if the thread really
/// moved. GPUI calls the scroll handler for every wheel event, those
/// without a delta included (end of a trackpad gesture).
fn close_menu_if_moved(list: &ListState, menu_at: &Cell<Option<Point<Pixels>>>, intents: &Intents) {
    if let Some(at) = menu_at.get()
        && list.scroll_px_offset_for_scrollbar() != at
    {
        menu_at.set(None);
        intents.send(Intent::MessageMenu(MessageMenuIntent::Close));
    }
}

/// Rapporte au modèle la place mesurée du fil (F35, F214).
fn report(list: &ListState, known: &Cell<Reported>, intents: &Intents, trigger: Trigger) {
    let now = if near_bottom(list) {
        Reading::Bottom
    } else {
        Reading::Above
    };
    let reported = known.get();
    if let Some(report) = decide(now, reported, trigger) {
        known.set(Reported {
            sent: Some(now),
            ..reported
        });
        intents.send(Intent::ThreadScrolled(report));
    }
}

/// Rapport à envoyer pour la place `now` : toujours à l'image qui suit le
/// dessin d'une remise à zéro ou d'un défilement posé, sinon seulement si
/// elle change ; jamais avant le premier défilement demandé, auquel il se
/// rattache. La place n'est lue que sur une liste dessinée telle qu'elle
/// est : si elle a changé depuis (éléments pas encore mesurés), rien ne
/// part, le dessin suivant la rapportera.
fn decide(now: Reading, reported: Reported, trigger: Trigger) -> Option<ScrollReport> {
    let serial = reported.applied?;
    let send = match trigger {
        Trigger::Frame(drawn) => drawn == reported.generation,
        Trigger::User => reported.drawn == reported.generation && reported.sent != Some(now),
    };
    send.then_some(ScrollReport {
        serial,
        reading: now,
    })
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
        newer: chat.newer,
        messages: Arc::clone(&chat.messages),
        scroll: chat.scroll,
    })
}

/// Où mène un défilement demandé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Bottom,
    /// Élément de la liste : le message, en haut de la zone visible.
    Item(usize),
}

/// Défilement à appliquer pour `order`, s'il n'a pas déjà été appliqué
/// (`applied`) et si son message est affiché.
fn target(messages: &[MessageView], order: ScrollOrder, applied: Option<u64>) -> Option<Target> {
    if applied == Some(order.serial) {
        return None;
    }
    match order.to {
        ScrollTo::Bottom => Some(Target::Bottom),
        ScrollTo::Message(id) => messages
            .iter()
            .position(|message| message.id == id)
            .map(|index| Target::Item(1 + index)),
    }
}

#[cfg(test)]
mod tests;
