//! Texte analysé des messages du canal affiché et spoilers révélés
//! (F190 à F194, F200). L'analyse (`crates/text`) est faite une fois par
//! message et gardée avec lui ; elle n'est refaite que si son texte ou le
//! réglage du canal change. Les spoilers révélés (F193) sont gardés ici,
//! chez moi seulement, et oubliés quand je change de canal, quand le
//! message est modifié ou quand le réglage du canal change.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use disvoice_protocol::{ChannelFormatting, ChannelId, MessageId};
use disvoice_text::{Block, Document, Line, Piece, code_ranges};

use crate::servers::ServerId;

pub(crate) mod excerpts;

/// Canal dont les messages sont gardés, avec son réglage.
pub(crate) type Place = (ServerId, ChannelId, ChannelFormatting);

/// Documents gardés des messages d'un canal.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bodies {
    place: Option<Place>,
    entries: HashMap<MessageId, Entry>,
    /// Extraits des messages cités par les messages chargés (F212), par
    /// identifiant du message cité.
    pub(crate) quotes: excerpts::Excerpts,
}

#[derive(Debug, Clone)]
struct Entry {
    /// Texte analysé, pour reconnaître une modification.
    body: String,
    document: Arc<Document>,
    /// Plages du code dans le texte brut, lues une fois quand le canal
    /// n'a pas de mise en forme (les mentions n'y sont pas actives, F198) ;
    /// vide sinon.
    raw_code: Arc<[Range<usize>]>,
    /// Rangs des spoilers révélés.
    revealed: BTreeSet<usize>,
}

/// Ce que l'écran lit d'un message gardé.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kept<'a> {
    pub(crate) document: &'a Arc<Document>,
    pub(crate) raw_code: &'a Arc<[Range<usize>]>,
    pub(crate) revealed: &'a BTreeSet<usize>,
}

impl Entry {
    fn new(body: &str, formatting: ChannelFormatting) -> Self {
        let raw_code = match formatting {
            ChannelFormatting::Enabled => Vec::new(),
            ChannelFormatting::Disabled => code_ranges(body),
        };
        Self {
            body: body.to_owned(),
            document: Arc::new(analyse(body, formatting)),
            raw_code: raw_code.into(),
            revealed: BTreeSet::new(),
        }
    }
}

/// Document d'un texte selon le réglage du canal : mis en forme, ou brut
/// avec ses liens (F200).
pub(crate) fn analyse(body: &str, formatting: ChannelFormatting) -> Document {
    match formatting {
        ChannelFormatting::Enabled => disvoice_text::parse(body),
        ChannelFormatting::Disabled => disvoice_text::plain(body),
    }
}

/// Nombre de spoilers d'un document.
fn spoilers(document: &Document) -> usize {
    let in_line = |line: &Line| {
        line.pieces
            .iter()
            .filter(|piece| matches!(piece, Piece::Spoiler(_)))
            .count()
    };
    let in_lines = |lines: &[Line]| lines.iter().map(in_line).sum::<usize>();
    document
        .blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                in_lines(lines)
            }
            Block::NumberedList(items) => items.iter().map(|item| in_line(&item.line)).sum(),
            Block::Code(_) => 0,
        })
        .sum()
}

impl Bodies {
    /// Met les documents à jour pour les messages chargés du canal affiché
    /// `place` : un autre canal ou un autre réglage oublie tout, un texte
    /// modifié refait son document et oublie ses spoilers révélés, un
    /// message disparu est oublié.
    pub(crate) fn sync<'a>(
        &mut self,
        place: Place,
        messages: impl IntoIterator<Item = (MessageId, &'a str)>,
    ) {
        if self.place != Some(place) {
            self.place = Some(place);
            self.entries.clear();
        }
        let formatting = place.2;
        let mut kept = HashMap::with_capacity(self.entries.len());
        for (id, body) in messages {
            let entry = match self.entries.remove(&id) {
                Some(entry) if entry.body == body => entry,
                Some(_) | None => Entry::new(body, formatting),
            };
            kept.insert(id, entry);
        }
        self.entries = kept;
    }

    /// Document gardé d'un message de `place`, plages du code brut et
    /// spoilers révélés ; `None` si le message n'a pas été vu par
    /// [`Self::sync`] avec ce texte et ce réglage.
    pub(crate) fn shown(&self, place: Place, id: MessageId, body: &str) -> Option<Kept<'_>> {
        if self.place != Some(place) {
            return None;
        }
        self.entries
            .get(&id)
            .filter(|entry| entry.body == body)
            .map(|entry| Kept {
                document: &entry.document,
                raw_code: &entry.raw_code,
                revealed: &entry.revealed,
            })
    }

    /// Révèle le spoiler de rang `spoiler` d'un message gardé (F193) ; un
    /// rang qui n'existe pas ne fait rien.
    pub(crate) fn reveal(&mut self, id: MessageId, spoiler: usize) {
        if let Some(entry) = self.entries.get_mut(&id)
            && spoiler < spoilers(&entry.document)
        {
            entry.revealed.insert(spoiler);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> MessageId {
        MessageId::new(value).unwrap()
    }

    fn place(channel: u64, formatting: ChannelFormatting) -> Place {
        (ServerId(1), ChannelId::new(channel).unwrap(), formatting)
    }

    fn enabled() -> Place {
        place(1, ChannelFormatting::Enabled)
    }

    fn revealed(bodies: &Bodies, place: Place, id: u64, body: &str) -> Vec<usize> {
        bodies
            .shown(place, MessageId::new(id).unwrap(), body)
            .map(|kept| kept.revealed.iter().copied().collect())
            .unwrap_or_default()
    }

    /// L'analyse est gardée : un second passage rend le même document.
    #[test]
    fn a_document_is_kept_while_its_text_is_unchanged() {
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), "**a**")]);
        let first = Arc::clone(bodies.shown(enabled(), id(1), "**a**").unwrap().document);
        bodies.sync(enabled(), [(id(1), "**a**")]);
        let second = bodies.shown(enabled(), id(1), "**a**").unwrap().document;
        assert!(Arc::ptr_eq(&first, second));
        // Un texte qui n'a pas été vu n'est pas servi.
        assert!(bodies.shown(enabled(), id(1), "**b**").is_none());
    }

    /// F198 : sans mise en forme, les plages du code brut sont lues une
    /// fois et gardées avec le document ; avec, il n'y en a pas.
    #[test]
    fn raw_code_ranges_are_kept_without_formatting() {
        let body = "a `@bob` b";
        let disabled = place(1, ChannelFormatting::Disabled);
        let mut bodies = Bodies::default();
        bodies.sync(disabled, [(id(1), body)]);
        let first = Arc::clone(bodies.shown(disabled, id(1), body).unwrap().raw_code);
        assert_eq!(first.first(), Some(&(2..8)));
        assert_eq!(first.len(), 1);
        bodies.sync(disabled, [(id(1), body)]);
        let second = bodies.shown(disabled, id(1), body).unwrap().raw_code;
        assert!(Arc::ptr_eq(&first, second));
        bodies.sync(enabled(), [(id(1), body)]);
        assert!(
            bodies
                .shown(enabled(), id(1), body)
                .unwrap()
                .raw_code
                .is_empty()
        );
    }

    /// F193 : un clic ne révèle qu'un spoiler ; le changement de canal, la
    /// modification et le changement de réglage les remasquent.
    #[test]
    fn revealed_spoilers_are_forgotten() {
        let body = "||un|| et ||deux||";
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), body), (id(2), body)]);
        bodies.reveal(id(1), 1);
        bodies.reveal(id(1), 7);
        assert_eq!(revealed(&bodies, enabled(), 1, body), [1]);
        assert!(revealed(&bodies, enabled(), 2, body).is_empty());

        // Modification : le document est refait, rien n'est révélé.
        bodies.sync(enabled(), [(id(1), "||un|| et ||trois||")]);
        assert!(revealed(&bodies, enabled(), 1, "||un|| et ||trois||").is_empty());

        // Changement de canal, puis retour.
        bodies.reveal(id(1), 0);
        let other = place(2, ChannelFormatting::Enabled);
        bodies.sync(other, []);
        bodies.sync(enabled(), [(id(1), "||un|| et ||trois||")]);
        assert!(revealed(&bodies, enabled(), 1, "||un|| et ||trois||").is_empty());

        // Changement de réglage.
        bodies.reveal(id(1), 0);
        let disabled = place(1, ChannelFormatting::Disabled);
        bodies.sync(disabled, [(id(1), "||un|| et ||trois||")]);
        bodies.reveal(id(1), 0);
        // Sans mise en forme, il n'y a pas de spoiler à révéler.
        assert!(revealed(&bodies, disabled, 1, "||un|| et ||trois||").is_empty());
        assert!(
            bodies
                .shown(enabled(), id(1), "||un|| et ||trois||")
                .is_none()
        );
    }

    /// Un message disparu du canal est oublié.
    #[test]
    fn a_deleted_message_is_purged() {
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), "a"), (id(2), "b")]);
        bodies.sync(enabled(), [(id(2), "b")]);
        assert!(bodies.shown(enabled(), id(1), "a").is_none());
        assert!(bodies.shown(enabled(), id(2), "b").is_some());
    }

    #[test]
    fn spoilers_are_counted_in_every_block() {
        let document = analyse(
            "||a||\n> ||b||\n- ||c|| ||d||\n1. ||e||\n```\n||f||\n```",
            ChannelFormatting::Enabled,
        );
        assert_eq!(spoilers(&document), 5);
    }
}
