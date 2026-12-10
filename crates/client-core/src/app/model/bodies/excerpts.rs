//! Extraits sur une ligne (F193), tirés par `crates/text` du texte
//! analysé selon le réglage du canal (F200). Ceux des épinglés de la liste
//! ouverte (F218) et des messages cités du fil (F212) sont gardés tant que
//! le texte et le réglage ne changent pas, pour que l'écran n'analyse
//! rien ; ceux de « On parle de vous » (F170), trois au plus, sont tirés à
//! l'affichage.

use std::collections::HashMap;

use disvoice_protocol::{ChannelFormatting, MessageId};
use disvoice_text::Excerpt;

use super::analyse;

/// Extrait d'un texte selon le réglage de son canal, spoilers masqués
/// (F193, F200).
pub(crate) fn excerpt(body: &str, formatting: ChannelFormatting) -> Excerpt {
    disvoice_text::excerpt(&analyse(body, formatting))
}

/// Extrait de chaque message, avec le texte dont il vient.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Excerpts {
    formatting: Option<ChannelFormatting>,
    kept: HashMap<MessageId, (String, Excerpt)>,
}

impl Excerpts {
    /// Met les extraits à jour pour ces messages, par identifiant et texte
    /// (un message peut revenir plusieurs fois) : seuls les nouveaux ou les
    /// modifiés sont analysés, tous si le réglage a changé.
    pub(crate) fn sync<'a>(
        &mut self,
        formatting: ChannelFormatting,
        messages: impl IntoIterator<Item = (MessageId, &'a str)>,
    ) {
        if self.formatting != Some(formatting) {
            self.formatting = Some(formatting);
            self.kept.clear();
        }
        let mut kept = HashMap::with_capacity(self.kept.len());
        for (id, body) in messages {
            if kept.contains_key(&id) {
                continue;
            }
            let entry = match self.kept.remove(&id) {
                Some((text, excerpt)) if text == body => (text, excerpt),
                Some(_) | None => (body.to_owned(), excerpt(body, formatting)),
            };
            kept.insert(id, entry);
        }
        self.kept = kept;
    }

    /// Extrait d'un message, s'il a été tiré.
    pub(crate) fn get(&self, id: MessageId) -> Option<&Excerpt> {
        self.kept.get(&id).map(|(_, excerpt)| excerpt)
    }
}
