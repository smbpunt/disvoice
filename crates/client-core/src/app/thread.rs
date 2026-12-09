//! Fil du chat affiché (F214, F35), en logique pure : s'il est en bas, le
//! message visé par le dernier saut, et le défilement demandé à
//! l'interface. Les messages chargés, eux, sont la fenêtre du canal dans
//! l'état du serveur ; le fil ne fait que la regarder.
//!
//! La place du fil n'a qu'une source : ce que l'interface en rapporte,
//! rattaché au dernier défilement demandé. Entre une demande et son
//! rapport, le fil est supposé là où la demande le met (en bas, ou sur un
//! message, donc remonté) ; un rapport d'avant la demande est ignoré.

use disvoice_protocol::{ChannelId, MessageId};

use crate::servers::ServerId;
use crate::state::WindowPlace;

/// Défilement que l'interface applique une fois, quand son numéro change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollOrder {
    /// Numéro croissant de la demande.
    pub serial: u64,
    /// Où aller.
    pub to: ScrollTo,
}

/// Destination d'un défilement demandé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollTo {
    /// Bas du fil.
    Bottom,
    /// Ce message, en haut de la zone visible.
    Message(MessageId),
}

/// Le fil est-il en bas ?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reading {
    /// En bas : un message qui arrive y est lu.
    #[default]
    Bottom,
    /// Remonté, ou placé sur un message : rien ne bouge et rien n'est lu.
    Above,
}

/// Place du fil rapportée par l'interface, après le défilement demandé de
/// numéro `serial` (le dernier qu'elle a appliqué).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollReport {
    /// Numéro du dernier défilement demandé appliqué.
    pub serial: u64,
    /// En bas ou non.
    pub reading: Reading,
}

/// Message visé par un saut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Focus {
    /// Aucun.
    #[default]
    Nothing,
    /// Page `around` attendue ; le message mis en évidence avant le saut
    /// le reste si le saut est refusé.
    Awaiting {
        target: MessageId,
        previous: Option<MessageId>,
    },
    /// Mis en évidence jusqu'au saut suivant ou au retour en bas.
    Shown(MessageId),
}

/// Fil du chat affiché.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Thread {
    /// Canal dont c'est le fil ; tout autre chat affiché repart en bas.
    channel: Option<(ServerId, ChannelId)>,
    focus: Focus,
    reading: Reading,
    /// Page suivante demandée après ce message (« Charger les messages
    /// suivants ») : à son arrivée, le fil se place sur son début.
    newer_from: Option<MessageId>,
    /// Dernier défilement demandé à l'interface.
    order: Option<ScrollOrder>,
    /// Numéro du dernier défilement, jamais remis à zéro.
    serial: u64,
}

impl Thread {
    /// Canal dont c'est le fil.
    pub(crate) fn channel(&self) -> Option<(ServerId, ChannelId)> {
        self.channel
    }

    /// Un autre chat est affiché (ou le même, rouvert) : il s'affiche sur
    /// ses derniers messages, sans mise en évidence (F214).
    pub(crate) fn reset(&mut self, channel: Option<(ServerId, ChannelId)>) {
        self.channel = channel;
        self.back_to_latest();
    }

    /// Les messages ont été remplacés (reconnexion, vue rafraîchie) : le
    /// fil n'est plus celui d'aucun canal, il repartira en bas.
    pub(crate) fn forget(&mut self) {
        self.channel = None;
    }

    /// Saut vers un message chargé : le fil défile jusqu'à lui et le met
    /// en évidence.
    pub(crate) fn show(&mut self, target: MessageId) {
        self.focus = Focus::Shown(target);
        self.reveal(target);
    }

    /// Saut vers un message à charger : la page `around` est attendue, le
    /// fil ne bouge pas encore.
    pub(crate) fn await_target(&mut self, target: MessageId) {
        self.newer_from = None;
        self.focus = Focus::Awaiting {
            target,
            previous: self.focused(),
        };
    }

    /// Une page est arrivée : le message attendu y est-il ? Le fil se
    /// place alors dessus.
    pub(crate) fn page_arrived(&mut self, loaded: impl Fn(MessageId) -> bool) {
        if let Focus::Awaiting { target, .. } = self.focus
            && loaded(target)
        {
            self.show(target);
        }
    }

    /// Le saut vers `target` est refusé (`not_found`) : le fil reste où il
    /// est, avec la mise en évidence d'avant.
    pub(crate) fn jump_failed(&mut self, target: MessageId) {
        if let Focus::Awaiting {
            target: awaited,
            previous,
        } = self.focus
            && awaited == target
        {
            self.focus = previous.map_or(Focus::Nothing, Focus::Shown);
        }
    }

    /// Page suivante demandée après `from`.
    pub(crate) fn newer_requested(&mut self, from: MessageId) {
        self.newer_from = Some(from);
    }

    /// Message après lequel la page suivante est attendue.
    pub(crate) fn newer_from(&self) -> Option<MessageId> {
        self.newer_from
    }

    /// La page suivante est arrivée (ou ne viendra plus) : le fil se place
    /// sur son premier message, s'il y en a un.
    pub(crate) fn newer_arrived(&mut self, first: Option<MessageId>) {
        self.newer_from = None;
        if let Some(first) = first {
            self.reveal(first);
        }
    }

    /// Le fil se place sur ce message, en haut de la zone visible, sans le
    /// mettre en évidence.
    fn reveal(&mut self, target: MessageId) {
        self.newer_from = None;
        self.reading = Reading::Above;
        self.scroll(ScrollTo::Message(target));
    }

    /// Retour aux derniers messages : bouton ou message envoyé (F214).
    pub(crate) fn back_to_latest(&mut self) {
        self.focus = Focus::Nothing;
        self.newer_from = None;
        self.reading = Reading::Bottom;
        self.scroll(ScrollTo::Bottom);
    }

    /// L'interface dit où est le fil ; rend `true` s'il vient d'arriver en
    /// bas. Un rapport d'avant le dernier défilement demandé est ignoré.
    pub(crate) fn scrolled(&mut self, report: ScrollReport) -> bool {
        if report.serial != self.serial {
            return false;
        }
        let arrived = report.reading == Reading::Bottom && self.reading == Reading::Above;
        self.reading = report.reading;
        arrived
    }

    /// Les derniers messages sont-ils sous les yeux : fil en bas, fenêtre
    /// aux derniers messages ? Seulement alors un message est lu (F35).
    pub(crate) fn sees_latest(&self, window: WindowPlace) -> bool {
        self.reading == Reading::Bottom && window == WindowPlace::Latest
    }

    /// Message mis en évidence.
    pub(crate) fn focused(&self) -> Option<MessageId> {
        match self.focus {
            Focus::Shown(id) => Some(id),
            Focus::Awaiting { previous, .. } => previous,
            Focus::Nothing => None,
        }
    }

    /// Message dont la page `around` est attendue.
    pub(crate) fn awaiting(&self) -> Option<MessageId> {
        match self.focus {
            Focus::Awaiting { target, .. } => Some(target),
            Focus::Shown(_) | Focus::Nothing => None,
        }
    }

    /// Dernier défilement demandé.
    pub(crate) fn order(&self) -> Option<ScrollOrder> {
        self.order
    }

    fn scroll(&mut self, to: ScrollTo) {
        self.serial += 1;
        self.order = Some(ScrollOrder {
            serial: self.serial,
            to,
        });
    }
}

#[cfg(test)]
mod tests;
