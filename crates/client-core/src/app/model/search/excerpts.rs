//! Extraits des résultats ouverts (F193, F222) : tirés par `crates/text`
//! (`search_excerpt`) du texte analysé selon le réglage de son canal
//! (F200), mots trouvés en évidence sauf dans un spoiler masqué ; gardés
//! tant que le texte et le réglage ne changent pas, pour que l'écran
//! n'analyse rien.

use std::collections::HashMap;

use disvoice_protocol::{ChannelFormatting, ChatMessage, MessageId};
use disvoice_text::{Excerpt, Query, search_excerpt};

use super::super::bodies::analyse;
use crate::state::ServerState;

/// Extrait de chaque résultat, avec le texte et le réglage dont il vient.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchExcerpts {
    kept: HashMap<MessageId, Kept>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    body: String,
    formatting: ChannelFormatting,
    excerpt: Excerpt,
}

impl SearchExcerpts {
    /// Met les extraits à jour pour ces résultats : seuls les nouveaux,
    /// les modifiés et ceux dont le canal a changé de réglage sont
    /// analysés. Un résultat d'un canal inconnu n'a pas d'extrait.
    pub(crate) fn sync<'a>(
        &mut self,
        query: &Query,
        messages: impl Iterator<Item = &'a ChatMessage>,
        state: &ServerState,
    ) {
        let mut kept = HashMap::with_capacity(self.kept.len());
        for message in messages {
            let Some(formatting) = formatting(state, message) else {
                continue;
            };
            let body = message.body.as_str();
            let entry = match self.kept.remove(&message.id) {
                Some(entry) if entry.body == body && entry.formatting == formatting => entry,
                Some(_) | None => Kept {
                    body: body.to_owned(),
                    formatting,
                    excerpt: search_excerpt(query, &analyse(body, formatting)),
                },
            };
            kept.insert(message.id, entry);
        }
        self.kept = kept;
    }

    /// Extrait d'un résultat, s'il a été tiré.
    pub(crate) fn get(&self, id: MessageId) -> Option<&Excerpt> {
        self.kept.get(&id).map(|entry| &entry.excerpt)
    }
}

/// Réglage de mise en forme du canal d'un message.
fn formatting(state: &ServerState, message: &ChatMessage) -> Option<ChannelFormatting> {
    state
        .channel(message.channel_id)
        .map(|channel| channel.formatting)
}
