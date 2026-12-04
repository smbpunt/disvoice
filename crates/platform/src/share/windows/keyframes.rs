//! Règles pures de l'encodeur autour des images clés : file de sortie
//! bornée qui ne laisse jamais passer une image dont la référence a été
//! jetée ([`Outbox`]), et surveillance d'une image clé demandée qui ne
//! vient pas ([`KeyWatch`]).

use std::collections::VecDeque;

/// Images données à l'encodeur après une demande d'image clé avant de la
/// déclarer en retard (un encodeur asynchrone a quelques images de retard).
pub(super) const KEY_DEADLINE_FRAMES: u32 = 8;

/// File des images encodées en attente d'être rendues (une par appel).
///
/// Au-delà de sa capacité, jeter seulement la plus ancienne casserait la
/// chaîne de références (elle peut être l'IDR) : toute la file est vidée,
/// les images ordinaires suivantes sont refusées jusqu'à la prochaine image
/// clé, et une image clé est réclamée ([`Outbox::take_key_request`]).
pub(super) struct Outbox<T> {
    pending: VecDeque<T>,
    capacity: usize,
    awaiting_key: bool,
    key_request: bool,
    /// Images acceptées depuis le début, et parmi elles les images clés.
    accepted: u64,
    keys: u64,
}

impl<T> Outbox<T> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            capacity: capacity.max(1),
            awaiting_key: false,
            key_request: false,
            accepted: 0,
            keys: 0,
        }
    }

    /// Range une image encodée ; `is_key` si c'est une image clé.
    pub(super) fn push(&mut self, frame: T, is_key: bool) {
        if self.awaiting_key && !is_key {
            return;
        }
        if self.pending.len() >= self.capacity {
            self.pending.clear();
            if !is_key {
                self.awaiting_key = true;
                self.key_request = true;
                return;
            }
        }
        if is_key {
            self.awaiting_key = false;
            self.keys += 1;
        }
        self.accepted += 1;
        self.pending.push_back(frame);
    }

    /// Prochaine image à rendre.
    pub(super) fn pop(&mut self) -> Option<T> {
        self.pending.pop_front()
    }

    /// Une image clé est-elle à forcer (file débordée) ? Remis à zéro.
    pub(super) fn take_key_request(&mut self) -> bool {
        std::mem::take(&mut self.key_request)
    }

    /// Images acceptées depuis le début (pour voir si un appel en a
    /// produit).
    pub(super) fn accepted(&self) -> u64 {
        self.accepted
    }

    /// Images clés acceptées depuis le début.
    pub(super) fn keys(&self) -> u64 {
        self.keys
    }

    /// Oublie tout (encodeur rouvert).
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.awaiting_key = false;
    }
}

/// Verdict sur une image clé demandée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyVerdict {
    /// Rien d'attendu, ou encore dans les temps.
    Fine,
    /// Aucune image clé après [`KEY_DEADLINE_FRAMES`] images : l'encodeur
    /// ignore la demande, il faut le rouvrir.
    Overdue,
}

/// Compte les images données depuis une demande d'image clé.
#[derive(Debug, Default)]
pub(super) struct KeyWatch {
    since_request: Option<u32>,
}

impl KeyWatch {
    /// Une image clé vient d'être demandée (une demande déjà en cours garde
    /// son compte).
    pub(super) fn requested(&mut self) {
        self.since_request.get_or_insert(0);
    }

    /// Une image clé est sortie.
    pub(super) fn key_seen(&mut self) {
        self.since_request = None;
    }

    /// Une image vient d'être donnée à l'encodeur.
    pub(super) fn frame_given(&mut self) -> KeyVerdict {
        let Some(count) = self.since_request.as_mut() else {
            return KeyVerdict::Fine;
        };
        *count += 1;
        if *count > KEY_DEADLINE_FRAMES {
            self.since_request = None;
            KeyVerdict::Overdue
        } else {
            KeyVerdict::Fine
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overflow_drops_everything_until_the_next_keyframe() {
        let mut outbox = Outbox::new(2);
        outbox.push("clé", true);
        outbox.push("p1", false);
        // Débordement : la file entière est jetée, une image clé réclamée.
        outbox.push("p2", false);
        assert_eq!(outbox.pop(), None);
        assert!(outbox.take_key_request());
        assert!(!outbox.take_key_request(), "réclamée une seule fois");
        // Les images ordinaires qui suivent référencent l'IDR jetée.
        outbox.push("p3", false);
        assert_eq!(outbox.pop(), None);
        outbox.push("clé 2", true);
        outbox.push("p4", false);
        assert_eq!(outbox.pop(), Some("clé 2"));
        assert_eq!(outbox.pop(), Some("p4"));
        assert_eq!((outbox.accepted(), outbox.keys()), (4, 2));
    }

    #[test]
    fn a_keyframe_that_overflows_the_queue_is_kept() {
        let mut outbox = Outbox::new(1);
        outbox.push("p1", false);
        outbox.push("clé", true);
        assert!(!outbox.take_key_request());
        assert_eq!(outbox.pop(), Some("clé"));
    }

    #[test]
    fn a_requested_keyframe_that_never_comes_is_overdue() {
        let mut watch = KeyWatch::default();
        assert_eq!(watch.frame_given(), KeyVerdict::Fine, "rien demandé");
        watch.requested();
        for _ in 0..KEY_DEADLINE_FRAMES {
            assert_eq!(watch.frame_given(), KeyVerdict::Fine);
        }
        // Une nouvelle demande ne remet pas le compte à zéro.
        watch.requested();
        assert_eq!(watch.frame_given(), KeyVerdict::Overdue);
        assert_eq!(
            watch.frame_given(),
            KeyVerdict::Fine,
            "verdict rendu une fois"
        );
        watch.requested();
        watch.frame_given();
        watch.key_seen();
        for _ in 0..=KEY_DEADLINE_FRAMES {
            assert_eq!(watch.frame_given(), KeyVerdict::Fine);
        }
    }
}
