//! Mentions côté interface : pseudos proposés à la frappe de `@` et
//! touches de leur liste (F113), son joué quand un message me mentionne
//! (F115). Qui est mentionné, c'est le serveur qui le dit (`mentions` du
//! message) ; le client ne fait que proposer du texte et le signaler.

use disvoice_protocol::{ChannelId, ChatMessage, EVERYONE_MENTION, Role};

use super::super::command::Command;
use super::super::composer::Arrow;
use super::super::intent::{Field, Intent};
use super::super::states::ServerStates;
use super::AppModel;
use crate::audio::{CueKind, Toggle};
use crate::state::ServerState;

/// Pseudos proposés dans un canal : utilisateurs en ligne et auteurs des
/// messages chargés, sauf soi-même ; `tous` pour un admin (F114).
pub(crate) fn candidates(state: &ServerState, channel: ChannelId) -> Vec<String> {
    let me = state.user_id();
    let online = state
        .users()
        .iter()
        .filter(|user| user.user_id != me)
        .map(|user| user.nickname.to_string());
    let messages = state.messages(channel);
    let authors = messages
        .iter()
        .filter(|message| message.author_id != me)
        .map(|message| message.author_nickname.to_string());
    let everyone = (state.role() == Role::Admin).then(|| EVERYONE_MENTION.to_owned());
    online.chain(authors).chain(everyone).collect()
}

/// Ce message, reçu en direct, me mentionne-t-il ? Jamais le sien, même
/// avec `@tous`.
pub(crate) fn mentions_me(state: &ServerState, message: &ChatMessage) -> bool {
    message.author_id != state.user_id() && message.mentions.mentions(state.user_id())
}

impl AppModel {
    /// Pseudos proposés dans le canal affiché.
    pub(crate) fn mention_candidates(&self, states: &dyn ServerStates) -> Vec<String> {
        self.current()
            .and_then(|(server, channel)| Some(candidates(states.state(server)?, channel)))
            .unwrap_or_default()
    }

    /// Entrée ou Tab dans la zone d'écriture valide le pseudo (ou l'emoji,
    /// F204) choisi, et Échap ferme la liste, quand elle est ouverte
    /// (F113) ; `true` si l'action a servi à la liste. La liste des emojis
    /// passe d'abord.
    pub(super) fn handled_by_suggestions(
        &mut self,
        intent: &Intent,
        states: &dyn ServerStates,
    ) -> bool {
        let validates = matches!(
            intent,
            Intent::Submit(Field::Composer) | Intent::FocusNext(Field::Composer)
        );
        let closes = *intent == Intent::Cancel && self.nothing_over_the_chat();
        if (validates || closes) && self.emoji_list_key(validates, states) {
            return true;
        }
        if (!validates && !closes) || !self.composer.mentioning() {
            return false;
        }
        let candidates = self.mention_candidates(states);
        if validates {
            self.composer.accept(None, &candidates, &mut self.revisions)
        } else {
            self.composer.dismiss(&candidates)
        }
    }

    /// Flèche haut ou bas dans la zone d'écriture (F113).
    pub(super) fn arrow(
        &mut self,
        field: Field,
        arrow: Arrow,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if field == Field::Composer && !self.emoji_list_arrow(arrow, states) {
            let candidates = self.mention_candidates(states);
            self.composer.arrow(arrow, &candidates);
        }
        Vec::new()
    }

    /// Place du curseur signalée par un champ ; seule la zone d'écriture
    /// la retient (F113).
    pub(super) fn caret(&mut self, field: Field, caret: usize) -> Vec<Command> {
        if field == Field::Composer {
            self.composer.moved(caret);
        }
        Vec::new()
    }

    /// Clic sur un pseudo proposé (F113).
    pub(super) fn pick_suggestion(
        &mut self,
        index: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.emoji_list_pick(index, states) {
            return Vec::new();
        }
        let candidates = self.mention_candidates(states);
        self.composer
            .accept(Some(index), &candidates, &mut self.revisions);
        Vec::new()
    }

    /// Son court pour un message reçu qui me mentionne, ou qui répond à un
    /// de mes messages si la case de F216 est cochée, si « Sons
    /// d'interface » est coché et le casque ouvert (F115, F215).
    pub(super) fn mention_cue(
        &self,
        state: &ServerState,
        message: &ChatMessage,
    ) -> Option<Command> {
        let wanted = self.prefs.audio.cues == Toggle::On && self.prefs.audio.mute.plays();
        (wanted && super::replies::notifies_me(state, message, self.interface.reply_notice))
            .then_some(Command::Cue(CueKind::Mention))
    }

    /// Rien n'est ouvert par-dessus le chat : Échap s'adresse à lui.
    pub(super) fn nothing_over_the_chat(&self) -> bool {
        self.modals.front().is_none()
            && self.form.is_none()
            && self.panel.is_none()
            && self.reacting.picker.is_none()
    }
}
