//! État des réactions sous les événements, dans tous les ordres (F206,
//! F207, F209, F210).

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelInfo, ChannelKind, ChannelName,
    ChatMessage, HistoryAnchor, HistoryMode, HistoryState, MentionSet, MessageBody, Nickname,
    PinState, Position, Role, ServerAccess, ServerMessage, ServerName, ServerSnapshot, Timestamp,
    VideoBitrate,
};

use super::super::ServerState;
use super::*;
use crate::connection::Welcome;

fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
    disvoice_protocol::Id::new(value).unwrap()
}

fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

fn state() -> ServerState {
    let channel = ChannelInfo {
        id: id(1),
        category_id: None,
        name: ChannelName::new("général").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::default(),
        audience: ChannelAudience::default(),
        formatting: ChannelFormatting::Enabled,
    };
    ServerState::from_welcome(&Welcome {
        user_id: id(1),
        role: Role::Member,
        server: ServerSnapshot {
            share_max_bitrate: VideoBitrate::DEFAULT,
            shares: Vec::new(),
            name: ServerName::new("Serveur").unwrap(),
            access: ServerAccess::Public,
            default_bitrate: Bitrate::DEFAULT,
            categories: Vec::new(),
            channels: vec![channel],
            users: Vec::new(),
            voice_states: Vec::new(),
            unread: Vec::new(),
        },
    })
}

fn message(value: u64) -> ChatMessage {
    ChatMessage {
        mentions: MentionSet::none(),
        id: id(value),
        channel_id: id(1),
        author_id: id(2),
        author_nickname: Nickname::new("bob").unwrap(),
        body: MessageBody::new("texte").unwrap(),
        created_at: Timestamp(0),
        edited_at: None,
        pin: PinState::Unpinned,
        reply: None,
    }
}

fn reaction(message: u64, text: &str, count: u32, own: OwnReaction) -> MessageReaction {
    MessageReaction {
        message_id: id(message),
        emoji: emoji(text),
        count: ReactionCount(count),
        own,
    }
}

/// Page d'historique demandée puis reçue : `ids` du plus récent au plus
/// ancien, avec ces réactions.
fn page(
    state: &mut ServerState,
    anchor: HistoryAnchor,
    ids: &[u64],
    reactions: Vec<MessageReaction>,
) {
    state.history_requested(id(1), anchor);
    state.apply(&ServerMessage::History {
        channel_id: id(1),
        messages: ids.iter().map(|value| message(*value)).collect(),
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions,
    });
}

/// Fil chargé de trois messages, 10, 11 et 12, et ces réactions.
fn loaded(reactions: Vec<MessageReaction>) -> ServerState {
    let mut state = state();
    page(&mut state, HistoryAnchor::Latest, &[12, 11, 10], reactions);
    state
}

fn changed(
    message: u64,
    text: &str,
    user: u64,
    change: ReactionChange,
    count: u32,
) -> ServerMessage {
    ServerMessage::ReactionChanged {
        channel_id: id(1),
        message_id: id(message),
        emoji: emoji(text),
        user_id: id(user),
        change,
        count: ReactionCount(count),
    }
}

/// Pastilles d'un message : emoji, nombre, la mienne.
fn chips(state: &ServerState, message: u64) -> Vec<(&'static str, u32, bool)> {
    state
        .reactions(id(1), id(message))
        .iter()
        .map(|chip| (chip.emoji.as_str(), chip.count, chip.mine))
        .collect()
}

use OwnReaction::{None as Not, Reacted};
use ReactionChange::{Added, Removed};

/// F206 : `history` donne les pastilles dans son ordre, ma réaction
/// comprise, pour les messages de sa page seulement.
#[test]
fn history_gives_the_chips_in_its_order() {
    let state = loaded(vec![
        reaction(11, "🎉", 2, Not),
        reaction(11, "👍", 1, Reacted),
        reaction(99, "😄", 1, Not),
    ]);
    assert_eq!(chips(&state, 11), [("🎉", 2, false), ("👍", 1, true)]);
    assert!(chips(&state, 10).is_empty());
    assert!(chips(&state, 99).is_empty());
}

/// F206, F207 : un emoji nouveau va à la fin, un nombre qui change ne
/// déplace rien, ma réaction suit mes ajouts et retraits ; à 0, la
/// pastille disparaît, et revient à la fin.
#[test]
fn live_changes_keep_the_order_and_append_new_emojis() {
    let mut state = loaded(vec![reaction(11, "🎉", 1, Not)]);
    state.apply(&changed(11, "👍", 3, Added, 1));
    state.apply(&changed(11, "😄", 1, Added, 1));
    assert_eq!(
        chips(&state, 11),
        [("🎉", 1, false), ("👍", 1, false), ("😄", 1, true)]
    );
    state.apply(&changed(11, "🎉", 1, Added, 2));
    assert_eq!(chips(&state, 11)[0], ("🎉", 2, true));
    state.apply(&changed(11, "🎉", 4, Removed, 1));
    assert_eq!(chips(&state, 11)[0], ("🎉", 1, true), "un autre se retire");
    state.apply(&changed(11, "🎉", 1, Removed, 0));
    assert_eq!(chips(&state, 11), [("👍", 1, false), ("😄", 1, true)]);
    state.apply(&changed(11, "🎉", 5, Added, 1));
    assert_eq!(chips(&state, 11)[2], ("🎉", 1, false));
}

/// Protocole : `count` à 0 pour une pastille inconnue ne crée rien.
#[test]
fn a_zero_count_never_creates_a_chip() {
    let mut state = loaded(Vec::new());
    state.apply(&changed(10, "👍", 2, Removed, 0));
    assert!(chips(&state, 10).is_empty());
}

/// F210 : `reaction_cleared` retire la pastille pour tous ; un emoji
/// absent ne change rien.
#[test]
fn a_cleared_emoji_disappears() {
    let mut state = loaded(vec![
        reaction(10, "👍", 3, Reacted),
        reaction(10, "🎉", 1, Not),
    ]);
    let cleared = |text| ServerMessage::ReactionCleared {
        channel_id: id(1),
        message_id: id(10),
        emoji: emoji(text),
    };
    state.apply(&cleared("😄"));
    state.apply(&cleared("👍"));
    assert_eq!(chips(&state, 10), [("🎉", 1, false)]);
}

/// F207 : supprimer un message supprime ses réactions ; un événement
/// arrivé ensuite (limite connue : `message_deleted` peut passer devant)
/// est ignoré, comme pour un message inconnu.
#[test]
fn a_deleted_or_unknown_message_has_no_chips() {
    let mut state = loaded(vec![reaction(12, "👍", 1, Not)]);
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: id(1),
        message_id: id(12),
    });
    assert!(chips(&state, 12).is_empty());
    state.apply(&changed(12, "👍", 3, Added, 2));
    state.apply(&changed(77, "👍", 3, Added, 1));
    assert!(chips(&state, 12).is_empty());
    assert!(chips(&state, 77).is_empty());
}

/// Un message modifié garde ses réactions.
#[test]
fn an_edited_message_keeps_its_chips() {
    let mut state = loaded(vec![reaction(10, "👍", 2, Reacted)]);
    let mut edited = message(10);
    edited.body = MessageBody::new("corrigé").unwrap();
    edited.edited_at = Some(Timestamp(5));
    state.apply(&ServerMessage::MessageEdited { message: edited });
    assert_eq!(chips(&state, 10), [("👍", 2, true)]);
}

/// F214 : fenêtre détachée, un message hors d'elle n'a pas de
/// réactions ; la page qui le charge apporte les siennes.
#[test]
fn a_message_out_of_the_window_waits_for_its_page() {
    let mut state = state();
    state.history_requested(id(1), HistoryAnchor::Around { message_id: id(5) });
    state.apply(&ServerMessage::History {
        channel_id: id(1),
        messages: vec![message(6), message(5), message(4)],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: Vec::new(),
    });
    state.apply(&ServerMessage::MessageCreated {
        message: message(40),
    });
    state.apply(&changed(40, "👍", 3, Added, 1));
    assert!(chips(&state, 40).is_empty());
    state.apply(&changed(5, "👍", 3, Added, 1));
    assert_eq!(chips(&state, 5), [("👍", 1, false)]);
}

/// `history` remplace l'état de ses messages : ce qui a été manqué ou
/// reçu dans le désordre est corrigé au rechargement.
#[test]
fn history_replaces_what_was_known() {
    let mut state = loaded(vec![reaction(10, "👍", 1, Not)]);
    // Deux réactions au même emoji diffusées dans l'ordre inverse : le
    // nombre affiché est l'avant-dernier, sans rien bloquer.
    state.apply(&changed(10, "👍", 3, Added, 3));
    state.apply(&changed(10, "👍", 4, Added, 2));
    assert_eq!(chips(&state, 10), [("👍", 2, false)]);
    page(
        &mut state,
        HistoryAnchor::Latest,
        &[12, 11, 10],
        vec![reaction(10, "🎉", 1, Reacted), reaction(10, "👍", 3, Not)],
    );
    assert_eq!(chips(&state, 10), [("🎉", 1, true), ("👍", 3, false)]);
}

/// Une page en retard, ignorée par la fenêtre, ne touche pas aux
/// réactions.
#[test]
fn an_ignored_page_changes_nothing() {
    let mut state = loaded(vec![reaction(10, "👍", 1, Not)]);
    state.apply(&ServerMessage::History {
        channel_id: id(1),
        messages: vec![message(10)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
    });
    assert_eq!(chips(&state, 10), [("👍", 1, false)]);
}

/// F205 : deux teintes de peau d'un même emoji font deux pastilles.
#[test]
fn two_skin_tones_are_two_chips() {
    let state = loaded(vec![
        reaction(10, "👍", 1, Not),
        reaction(10, "👍🏽", 2, Reacted),
    ]);
    assert_eq!(chips(&state, 10), [("👍", 1, false), ("👍🏽", 2, true)]);
}

/// F214 : une page `around` remplace la fenêtre ; les réactions des
/// messages qui en sortent sont oubliées.
#[test]
fn a_page_around_forgets_the_reactions_left_behind() {
    let mut state = loaded(vec![reaction(12, "👍", 1, Not)]);
    state.history_requested(id(1), HistoryAnchor::Around { message_id: id(5) });
    state.apply(&ServerMessage::History {
        channel_id: id(1),
        messages: vec![message(6), message(5), message(4)],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: vec![reaction(5, "🎉", 1, Not)],
    });
    assert!(chips(&state, 12).is_empty());
    assert_eq!(chips(&state, 5), [("🎉", 1, false)]);
}
