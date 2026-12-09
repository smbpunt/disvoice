//! Extraits des épinglés de la liste ouverte (F193, F218) : tirés par
//! `crates/text` du texte analysé selon le réglage du canal (F200), gardés
//! tant que le texte et le réglage ne changent pas, pour que l'écran
//! n'analyse rien.

use std::collections::HashMap;

use disvoice_protocol::{ChannelFormatting, ChatMessage, MessageId};
use disvoice_text::Excerpt;

use super::super::bodies::analyse;

/// Extrait de chaque épinglé, avec le texte dont il vient.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Excerpts {
    formatting: Option<ChannelFormatting>,
    kept: HashMap<MessageId, (String, Excerpt)>,
}

impl Excerpts {
    /// Met les extraits à jour pour ces messages : seuls les nouveaux ou
    /// les modifiés sont analysés, tous si le réglage a changé.
    pub(crate) fn sync<'a>(
        &mut self,
        formatting: ChannelFormatting,
        messages: impl Iterator<Item = &'a ChatMessage>,
    ) {
        if self.formatting != Some(formatting) {
            self.formatting = Some(formatting);
            self.kept.clear();
        }
        let mut kept = HashMap::with_capacity(self.kept.len());
        for message in messages {
            let body = message.body.as_str();
            let entry = match self.kept.remove(&message.id) {
                Some((text, excerpt)) if text == body => (text, excerpt),
                Some(_) | None => (
                    body.to_owned(),
                    disvoice_text::excerpt(&analyse(body, formatting)),
                ),
            };
            kept.insert(message.id, entry);
        }
        self.kept = kept;
    }

    /// Extrait d'un épinglé, s'il a été tiré.
    pub(crate) fn get(&self, id: MessageId) -> Option<&Excerpt> {
        self.kept.get(&id).map(|(_, excerpt)| excerpt)
    }
}
