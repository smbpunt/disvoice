//! Réponses côté modèle (F211 à F216) : « Répondre » et sa bande, envoi
//! refusé parce que le message visé n'existe plus, case « Me prévenir
//! quand on répond à mes messages », et ce qui compte comme une réponse
//! qui me prévient. Les compteurs viennent de l'état connu
//! (`UnreadCount.replies` et messages reçus en direct) ; seul le modèle
//! décide s'ils comptent.

use disvoice_protocol::{ChannelId, ChatMessage, ErrorCode, MessageId, Reply};

use super::super::command::{Command, Purpose};
use super::super::composer::{ReplyTarget, SentReply};
use super::super::intent::ReplyIntent;
use super::super::interface_prefs::ReplyNotice;
use super::super::states::ServerStates;
use super::{AppModel, Slot, mentions_me};
use crate::i18n::{ReplyLabel, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Ce message me prévient-il comme une mention (F115, F215) : il me
/// mentionne, ou il répond à un de mes messages et la case de F216 est
/// cochée. Jamais le mien.
pub(crate) fn notifies_me(state: &ServerState, message: &ChatMessage, notice: ReplyNotice) -> bool {
    mentions_me(state, message) || (notice == ReplyNotice::On && state.replies_to_me(message))
}

/// Dernier message non lu d'un canal qui me prévient, reçu pendant la
/// session (F170) : mention, ou réponse si la case est cochée.
pub(crate) fn last_unread_notice(
    state: &ServerState,
    channel: ChannelId,
    notice: ReplyNotice,
) -> Option<&ChatMessage> {
    let mention = state.last_unread_mention(channel);
    let reply = match notice {
        ReplyNotice::On => state.last_unread_reply(channel),
        ReplyNotice::Off => None,
    };
    mention
        .into_iter()
        .chain(reply)
        .max_by_key(|message| message.id)
}

/// Message cité lisible d'une réponse, et son texte : de quoi tirer
/// l'extrait de sa ligne (F212).
pub(crate) fn cited(message: &ChatMessage) -> Option<(MessageId, &str)> {
    match message.reply.as_ref()? {
        Reply::Available {
            message_id, body, ..
        } => Some((*message_id, body.as_str())),
        Reply::Unavailable => None,
    }
}

/// Le serveur a-t-il refusé une réponse parce que le message visé
/// n'existe plus, ou n'est plus lisible (F211) ?
pub(super) fn target_gone(error: &RequestError) -> bool {
    matches!(error, RequestError::Rejected(ErrorCode::NotFound))
}

impl AppModel {
    /// Actions sur les réponses.
    pub(super) fn reply_intent(
        &mut self,
        action: ReplyIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ReplyIntent::Start(id) => self.start_reply(id, states),
            ReplyIntent::Cancel => {
                self.composer.cancel_reply();
            }
            ReplyIntent::ToggleNotice => {
                self.interface.reply_notice = self.interface.reply_notice.toggled();
                return vec![Command::SaveInterface(self.interface)];
            }
        }
        Vec::new()
    }

    /// « Répondre » sur un message chargé du canal affiché, serveur
    /// connecté, hors modification d'un message (F211).
    fn start_reply(&mut self, id: MessageId, states: &dyn ServerStates) {
        let Some((server, channel)) = self.current() else {
            return;
        };
        if !self.slot(server).is_some_and(Slot::is_online) {
            return;
        }
        let target = states
            .state(server)
            .and_then(|state| state.loaded_message(channel, id))
            .map(|message| ReplyTarget {
                message: id,
                author: message.author_nickname.to_string(),
            });
        if let Some(target) = target {
            self.composer.start_reply(target);
        }
    }

    /// Un message est supprimé : la bande du canal affiché qui le visait
    /// disparaît, le brouillon reste (F211).
    pub(super) fn reply_target_deleted(&mut self, server: ServerId, message: MessageId) {
        if self.selected() == Some(server) {
            self.composer.reply_target_deleted(message);
        }
    }

    /// Réponse non envoyée (F211) : le texte revient dans la saisie. Le
    /// message visé disparu (`not_found`), sans la bande, avec un avis à
    /// part ; sinon avec la bande, si le canal de l'envoi est toujours
    /// affiché et que le message visé y est toujours chargé, et l'avis
    /// d'un envoi échoué.
    pub(super) fn reply_failed(
        &mut self,
        server: ServerId,
        sent: SentReply,
        error: &RequestError,
        states: &dyn ServerStates,
    ) {
        if target_gone(error) {
            self.composer
                .restore_reply(&sent.body, None, &mut self.revisions);
            self.notice = Some(Translated::new(|lang| {
                ReplyLabel::TargetGone.text(lang).to_owned()
            }));
            return;
        }
        let shown = self.current() == Some((server, sent.channel))
            && states
                .state(server)
                .and_then(|state| state.loaded_message(sent.channel, sent.target.message))
                .is_some();
        let target = shown.then_some(sent.target);
        self.composer
            .restore_reply(&sent.body, target, &mut self.revisions);
        self.request_failed(server, Purpose::Send(sent.body), error);
    }
}
