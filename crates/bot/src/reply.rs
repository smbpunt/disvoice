//! Réponse affichée au fil de l'eau (F97) : le texte reçu du LLM est
//! découpé en messages de 2 000 caractères au plus, et l'affichage n'est
//! mis à jour qu'une fois par seconde au plus. Logique pure : le module dit
//! quoi poster ou modifier, l'heure est passée en paramètre.

use std::time::{Duration, Instant};

use disvoice_protocol::MAX_MESSAGE_CHARS;

/// Écart minimal entre deux mises à jour de l'affichage.
pub const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

/// Ce qu'il faut faire dans le canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyAction {
    /// Poster un nouveau message (morceau `index` de la réponse).
    Post {
        /// Rang du morceau.
        index: usize,
        /// Texte.
        text: String,
    },
    /// Modifier le message déjà posté pour le morceau `index`.
    Edit {
        /// Rang du morceau.
        index: usize,
        /// Nouveau texte.
        text: String,
    },
}

/// Réponse en cours.
#[derive(Debug, Default)]
pub struct Reply {
    text: String,
    shown: Vec<String>,
    last_update: Option<Instant>,
}

impl Reply {
    /// Ajoute du texte ; les caractères de contrôle (hors saut de ligne et
    /// tabulation) sont retirés, un message de chat ne les accepte pas.
    pub fn push(&mut self, delta: &str) {
        self.text.extend(
            delta
                .chars()
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t')),
        );
    }

    /// Ajoute un paragraphe (avis du bot, erreur expliquée).
    pub fn push_paragraph(&mut self, paragraph: &str) {
        if !self.text.trim().is_empty() {
            self.push("\n\n");
        }
        self.push(paragraph);
    }

    /// Rien n'a été écrit ?
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Attente avant la prochaine mise à jour possible ; `None` si
    /// l'affichage est à jour.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        if split(&self.text) == self.shown {
            return None;
        }
        Some(match self.last_update {
            Some(last) => UPDATE_INTERVAL.saturating_sub(now.saturating_duration_since(last)),
            None => Duration::ZERO,
        })
    }

    /// Mises à jour à faire maintenant : aucune si l'affichage est à jour
    /// ou si la dernière date de moins d'une seconde.
    pub fn due(&mut self, now: Instant) -> Vec<ReplyAction> {
        if self.wait(now) != Some(Duration::ZERO) {
            return Vec::new();
        }
        let pieces = split(&self.text);
        let mut actions = Vec::new();
        for (index, piece) in pieces.iter().enumerate() {
            match self.shown.get(index) {
                None => actions.push(ReplyAction::Post {
                    index,
                    text: piece.clone(),
                }),
                Some(shown) if shown != piece => actions.push(ReplyAction::Edit {
                    index,
                    text: piece.clone(),
                }),
                Some(_) => {}
            }
        }
        self.shown = pieces;
        self.last_update = Some(now);
        actions
    }
}

/// Découpe un texte en morceaux non vides de 2 000 caractères au plus,
/// de préférence à un saut de ligne, sinon à une espace. Une coupure, une
/// fois le morceau plein, ne bouge plus quand le texte s'allonge.
pub fn split(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = rest
            .char_indices()
            .nth(MAX_MESSAGE_CHARS)
            .map_or(rest.len(), |(at, _)| at);
        let cut = if end == rest.len() {
            end
        } else {
            let window = &rest[..end];
            window
                .rfind('\n')
                .or_else(|| window.rfind(' '))
                .filter(|&at| at > end / 2)
                .unwrap_or(end)
        };
        let piece = rest[..cut].trim_end();
        if !piece.is_empty() {
            pieces.push(piece.to_owned());
        }
        rest = rest[cut..].trim_start();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    /// Premier texte posté tout de suite, puis au plus une mise à jour par
    /// seconde, jusqu'au texte final.
    #[test]
    fn updates_are_at_most_one_per_second() {
        let start = Instant::now();
        let mut reply = Reply::default();
        assert_eq!(reply.wait(start), None);
        reply.push("Bon");
        assert_eq!(
            reply.due(start),
            vec![ReplyAction::Post {
                index: 0,
                text: "Bon".into()
            }]
        );
        reply.push("jour");
        assert!(reply.due(at(start, 400)).is_empty());
        assert_eq!(reply.wait(at(start, 400)), Some(Duration::from_millis(600)));
        reply.push(" !");
        assert_eq!(
            reply.due(at(start, 1000)),
            vec![ReplyAction::Edit {
                index: 0,
                text: "Bonjour !".into()
            }]
        );
        assert_eq!(reply.wait(at(start, 1500)), None, "à jour");
    }

    /// Au-delà de 2 000 caractères, la réponse continue dans un nouveau
    /// message ; le premier est figé à une fin de ligne.
    #[test]
    fn long_reply_continues_in_a_new_message() {
        let start = Instant::now();
        let mut reply = Reply::default();
        let line = format!("{}\n", "a".repeat(99));
        reply.push(&line.repeat(19));
        assert_eq!(reply.due(start).len(), 1);
        reply.push(&line.repeat(5));
        let actions = reply.due(at(start, 1000));
        assert_eq!(actions.len(), 2, "{actions:?}");
        let ReplyAction::Edit { index: 0, text } = &actions[0] else {
            panic!("{actions:?}");
        };
        assert_eq!(text.chars().count(), 20 * 100 - 1);
        assert!(matches!(&actions[1], ReplyAction::Post { index: 1, .. }));
        reply.push("fin");
        let actions = reply.due(at(start, 2000));
        assert!(
            matches!(&actions[..], [ReplyAction::Edit { index: 1, .. }]),
            "{actions:?}"
        );
    }

    #[test]
    fn split_keeps_pieces_bounded_and_non_blank() {
        let text = "é".repeat(4_500);
        let pieces = split(&text);
        assert_eq!(pieces.len(), 3);
        assert!(
            pieces
                .iter()
                .all(|piece| piece.chars().count() <= MAX_MESSAGE_CHARS)
        );
        assert_eq!(pieces.concat(), text, "coupure franche sans espace");
        assert!(split("  \n \n").is_empty());
        let words = "mot ".repeat(600);
        let pieces = split(&words);
        assert!(pieces[0].ends_with("mot"), "coupé à une espace");
    }

    #[test]
    fn control_characters_are_dropped() {
        let mut reply = Reply::default();
        reply.push("a\u{0}b\r\nc\td");
        assert_eq!(split(&reply.text), vec!["ab\nc\td".to_owned()]);
        assert!(!reply.is_blank());
        reply.push_paragraph("note");
        assert!(reply.text.ends_with("d\n\nnote"));
    }
}
