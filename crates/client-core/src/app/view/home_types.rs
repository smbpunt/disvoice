//! Ce que l'interface dessine de l'accueil (F167 à F171).

use disvoice_protocol::ChannelId;

use super::ParticipantView;
use crate::app::Monogram;
use crate::servers::ServerId;

/// Écran d'accueil, quand au moins un serveur est ajouté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeView {
    /// « Depuis votre dernier passage · {jour}, {heure} » ; absente au tout
    /// premier lancement (F167).
    pub last_visit: Option<String>,
    /// « {n} serveur(s) injoignable(s) », s'il y en a (F151).
    pub unreachable: Option<String>,
    /// Accueil ordinaire ou calme (F171).
    pub page: HomePage,
}

/// Accueil ordinaire ou calme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomePage {
    /// Mentions ou plus de 10 non-lus : chiffres, cartes, mentions.
    Busy(BusyHomeView),
    /// Aucune mention et 10 non-lus au plus (F171).
    Calm(CalmHomeView),
}

/// Accueil ordinaire (F167 à F170).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyHomeView {
    /// « Bon retour, {pseudo}. », suivi en second ton de
    /// [`WelcomeLabel::WhatAwaits`](crate::i18n::WelcomeLabel::WhatAwaits).
    pub title: String,
    /// Les cinq chiffres, dans l'ordre d'affichage (F168).
    pub figures: Vec<FigureView>,
    /// Cartes des serveurs actifs, 5 au plus, triées (F169).
    pub cards: Vec<HomeCardView>,
    /// Entrées montrées de « On parle de vous » ; vide : pas de colonne
    /// (F170).
    pub mentions: Vec<MentionEntryView>,
    /// « Voir les {n} autres mentions », tant qu'il en reste de cachées ;
    /// un clic transmet `Intent::ShowAllMentions`.
    pub more_mentions: Option<String>,
}

/// Chiffre de la bande de l'accueil (F168).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HomeFigure {
    /// « messages non lus ».
    Unread,
    /// « mentions de votre nom ».
    PersonalMentions,
    /// « mentions @tous ».
    EveryoneMentions,
    /// « serveurs actifs ».
    ActiveServers,
    /// « personnes en vocal ».
    InVoice,
}

/// Un chiffre de la bande, sur les serveurs connectés seuls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FigureView {
    /// Ce qui est compté.
    pub figure: HomeFigure,
    /// Valeur.
    pub value: u64,
    /// En corail : mentions de votre nom, quand il y en a (F168).
    pub alert: bool,
}

/// Carte d'un serveur actif (F169) ; un clic transmet
/// `Intent::OpenHomeCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeCardView {
    /// Serveur.
    pub server: ServerId,
    /// Initiales et teinte du serveur.
    pub monogram: Monogram,
    /// Nom du serveur.
    pub name: String,
    /// « {n} en ligne ».
    pub online: String,
    /// « {n} non lus ».
    pub unread: String,
    /// Mentions non lues, personnelles et `@tous` ensemble, s'il y en a.
    pub mentions: Option<String>,
    /// Salon vocal le plus peuplé, s'il y a quelqu'un en vocal.
    pub voice: Option<CardVoiceView>,
}

/// Vocal d'une carte : « {salon} · {n} en vocal » et « Rejoindre »
/// (`Intent::JoinFromHome`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardVoiceView {
    /// Salon vocal.
    pub channel: ChannelId,
    /// « {salon} · {n} en vocal ».
    pub text: String,
}

/// Entrée de « On parle de vous » (F170) ; un clic transmet
/// `Intent::OpenHomeChannel`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionEntryView {
    /// Serveur.
    pub server: ServerId,
    /// Salon.
    pub channel: ChannelId,
    /// Initiales de l'auteur du message connu, sinon du serveur.
    pub monogram: Monogram,
    /// « {serveur} · #{salon} ».
    pub place: String,
    /// Mentions non lues du salon.
    pub count: String,
    /// Dernier message qui me mentionne, s'il a été reçu depuis le
    /// lancement.
    pub message: Option<MentionMessageView>,
}

/// Message d'une entrée de « On parle de vous ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionMessageView {
    /// Pseudo de l'auteur.
    pub author: String,
    /// Date et heure, dans la langue de l'interface (F188).
    pub time: String,
    /// Extrait du texte (F193 : spoilers masqués, sans signes), montré
    /// sur deux lignes au plus.
    pub text: Vec<super::ExcerptPart>,
}

/// Accueil calme (F171).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalmHomeView {
    /// « Tout est calme, {pseudo}. ».
    pub title: String,
    /// « {n} salons parlent en ce moment. », en second ton.
    pub talking: String,
    /// « {n} messages non lus, aucune mention. » ou « Tout est lu. ».
    pub reading: String,
    /// « En direct » : un salon vocal occupé par carte, les plus peuplés
    /// d'abord.
    pub live: Vec<LiveRoomView>,
    /// « Ailleurs, tout est à jour », s'il y a des pastilles.
    pub elsewhere: Option<String>,
    /// Les autres serveurs, en pastilles.
    pub others: Vec<ServerChipView>,
}

/// Carte « En direct » d'un salon vocal occupé (F171).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRoomView {
    /// Serveur.
    pub server: ServerId,
    /// Salon vocal.
    pub channel: ChannelId,
    /// Initiales et teinte du serveur.
    pub monogram: Monogram,
    /// Nom du salon.
    pub room: String,
    /// Nom du serveur.
    pub server_name: String,
    /// Quatre participants au plus, avec qui parle.
    pub faces: Vec<ParticipantView>,
    /// « Rom, Shadow, Kita et 2 autres ».
    pub names: String,
    /// J'y suis : « Revenir à l'appel » au lieu de « Rejoindre l'appel ».
    pub joined: bool,
}

/// Pastille d'un autre serveur de l'accueil calme (F171) ; un clic
/// transmet `Intent::OpenHomeCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerChipView {
    /// Serveur.
    pub server: ServerId,
    /// Initiales et teinte.
    pub monogram: Monogram,
    /// Nom.
    pub name: String,
    /// Non-lus, s'il y en a (serveur connecté seulement).
    pub unread: Option<String>,
}
