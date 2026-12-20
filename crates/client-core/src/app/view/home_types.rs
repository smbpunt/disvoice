//! What the interface draws of the home (F167 to F171).

use disvoice_protocol::ChannelId;

use super::ParticipantView;
use crate::app::Monogram;
use crate::app::PhotoKey;
use crate::app::intent::CardTarget;
use crate::servers::ServerId;

/// Home screen, when at least one server is added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeView {
    /// "Since your last visit · {day}, {time}"; absent at the very
    /// first launch (F167).
    pub last_visit: Option<String>,
    /// « {n} serveur(s) injoignable(s) », s'il y en a (F151).
    pub unreachable: Option<String>,
    /// Ordinary or calm home (F171).
    pub page: HomePage,
    /// « Amis en ligne », under either home (F372).
    pub friends: Option<super::FriendsView>,
}

/// Ordinary or calm home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomePage {
    /// Mentions or more than 10 unreads: figures, cards, mentions.
    Busy(BusyHomeView),
    /// No mention and at most 10 unreads (F171).
    Calm(CalmHomeView),
}

/// Ordinary home (F167 to F170).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyHomeView {
    /// « Bon retour, {pseudo}. », suivi en second ton de
    /// [`WelcomeLabel::WhatAwaits`](crate::i18n::WelcomeLabel::WhatAwaits).
    pub title: String,
    /// The six figures, in display order (F168, F324).
    pub figures: Vec<FigureView>,
    /// Cards of the active servers, 5 at most, sorted (F169).
    pub cards: Vec<HomeCardView>,
    /// Shown entries of "Talking about you"; empty: no column
    /// (F170).
    pub mentions: Vec<MentionEntryView>,
    /// "See the other {n} mentions", as long as some remain hidden;
    /// a click sends `Intent::ShowAllMentions`.
    pub more_mentions: Option<String>,
}

/// Figure of the home strip (F168).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HomeFigure {
    /// « messages non lus ».
    Unread,
    /// « mentions de votre nom ».
    PersonalMentions,
    /// « messages privés »: unread direct messages (F324).
    DirectMessages,
    /// « mentions @tous ».
    EveryoneMentions,
    /// « serveurs actifs ».
    ActiveServers,
    /// « personnes en vocal ».
    InVoice,
}

/// A figure of the strip, over connected servers only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FigureView {
    /// What is counted.
    pub figure: HomeFigure,
    /// Valeur.
    pub value: u64,
    /// En corail : mentions de votre nom, quand il y en a (F168).
    pub alert: bool,
}

/// Card of an active server (F169); a click sends
/// `Intent::OpenHomeCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeCardView {
    /// Server.
    pub server: ServerId,
    /// Initials and tint of the server.
    pub monogram: Monogram,
    /// Picture of the server, once in memory (F363).
    pub photo: Option<PhotoKey>,
    /// Server name.
    pub name: String,
    /// « {n} en ligne · {m} membres » (F314).
    pub online: String,
    /// « {n} non lus ».
    pub unread: String,
    /// Unread mentions, personal and `@all` together, if any.
    pub mentions: Option<String>,
    /// Most populated voice room, if someone is in voice.
    pub voice: Option<CardVoiceView>,
}

/// Voice of a card: "{room} · {n} in voice" and "Join"
/// (`Intent::JoinFromHome`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardVoiceView {
    /// Salon vocal.
    pub channel: ChannelId,
    /// « {salon} · {n} en vocal ».
    pub text: String,
}

/// Entry of "Talking about you" (F170); a click sends
/// `Intent::OpenHomeChannel`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionEntryView {
    /// Server.
    pub server: ServerId,
    /// Channel.
    pub channel: ChannelId,
    /// Initials of the author of the known message, otherwise of the server.
    pub monogram: Monogram,
    /// Picture of the author of the known message (F300), otherwise of the
    /// server (F363), once in memory.
    pub photo: Option<PhotoKey>,
    /// « {serveur} · #{salon} ».
    pub place: String,
    /// Unread mentions of the room.
    pub count: String,
    /// Last message that mentions me, if it was received since
    /// launch.
    pub message: Option<MentionMessageView>,
}

/// Message of an entry of "Talking about you".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionMessageView {
    /// Nickname of the author.
    pub author: String,
    /// Card of the author on the server of the entry, opened by the
    /// avatar of the entry (F308).
    pub author_card: CardTarget,
    /// Date and time, in the interface language (F188).
    pub time: String,
    /// Excerpt of the text (F193: spoilers hidden, without markers), shown
    /// on two lines at most.
    pub text: Vec<super::ExcerptPart>,
}

/// Accueil calme (F171).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalmHomeView {
    /// "Everything is calm, {nickname}.".
    pub title: String,
    /// "{n} rooms are talking right now.", in a second tone.
    pub talking: String,
    /// "{n} unread messages, no mention." or "Everything is read.".
    pub reading: String,
    /// "Live": one busy voice room per card, the most populated
    /// first.
    pub live: Vec<LiveRoomView>,
    /// "Elsewhere, everything is up to date", if there are pills.
    pub elsewhere: Option<String>,
    /// Les autres serveurs, en pastilles.
    pub others: Vec<ServerChipView>,
}

/// "Live" card of a busy voice room (F171).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRoomView {
    /// Server.
    pub server: ServerId,
    /// Salon vocal.
    pub channel: ChannelId,
    /// Initials and tint of the server.
    pub monogram: Monogram,
    /// Picture of the server, once in memory (F363).
    pub photo: Option<PhotoKey>,
    /// Room name.
    pub room: String,
    /// Server name.
    pub server_name: String,
    /// Four participants at most, with who is speaking.
    pub faces: Vec<ParticipantView>,
    /// "Rom, Shadow, Kita and 2 others".
    pub names: String,
    /// I am in it: "Back to the call" instead of "Join the call".
    pub joined: bool,
}

/// Pill of another server of the calm home (F171); a click
/// sends `Intent::OpenHomeCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerChipView {
    /// Server.
    pub server: ServerId,
    /// Initials and tint.
    pub monogram: Monogram,
    /// Picture of the server, once in memory (F363).
    pub photo: Option<PhotoKey>,
    /// Name.
    pub name: String,
    /// Unreads, if any (connected server only).
    pub unread: Option<String>,
}
