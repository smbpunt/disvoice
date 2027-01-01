//! Accueil de la V1.4 (F167 à F172) : bonjour et dernière visite, bande
//! de chiffres, cartes, « On parle de vous », accueil calme.

use super::{Lang, en, fr};
use crate::app::HomeFigure;
use crate::app::home::live::People;
use crate::app::home::visit::LastVisit;

/// Libellé de l'accueil, sans paramètre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeLabel {
    /// Titre sans serveur (F167, F172).
    Welcome,
    /// Second ton du bonjour (F167).
    WhatAwaits,
    /// Libellé d'un chiffre de la bande (F168).
    Figure(HomeFigure),
    /// Lien vers l'onglet « Vos serveurs » (F169).
    SeeAllAndSort,
    /// Rejoindre le salon d'une carte (F169).
    Join,
    /// Titre de la colonne des mentions (F170).
    AboutYou,
    /// Titre des salons vocaux occupés de l'accueil calme (F171).
    Live,
    /// Rejoindre le salon d'une carte « En direct » (F171).
    JoinCall,
    /// Ouvrir le serveur d'une carte « En direct » (F171).
    OpenServer,
    /// Titre des pastilles des autres serveurs (F171).
    ElsewhereUpToDate,
    /// Lien vers l'onglet « Vos serveurs » de l'accueil calme (F171).
    SeeAllServers,
}

impl WelcomeLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::welcome::label(self),
            Lang::En => en::welcome::label(self),
        }
    }
}

/// Phrase de l'accueil, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WelcomeText {
    /// « Depuis votre dernier passage · {jour}, {heure} » (F167).
    LastVisit(LastVisit),
    /// « Bon retour, {pseudo}. » (F167).
    Greeting(String),
    /// « Tout est calme, {pseudo}. » (F171).
    Calm(String),
    /// Salons vocaux occupés en ce moment (F171).
    Talking(usize),
    /// Non-lus de l'accueil calme, qui n'a aucune mention (F171).
    CalmReading(u64),
    /// "{n} online · {m} members" of a server (F169, F314): the
    /// connected people I see, then the members.
    Online {
        /// Visible connected people.
        online: usize,
        /// Identities ever connected, banned ones included; `None` if the
        /// server does not tell me (F602).
        members: Option<u64>,
    },
    /// Non-lus d'un serveur (F169).
    Unread(u64),
    /// « {salon} · {n} en vocal » (F169).
    RoomInVoice(String, usize),
    /// « {serveur} · #{salon} » (F170).
    Place(String, String),
    /// Noms des personnes d'un salon (F171).
    People(People),
    /// « Voir les {n} autres mentions » (F170).
    MoreMentions(usize),
}

impl WelcomeText {
    /// Texte dans la langue demandée.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::welcome::text(self),
            Lang::En => en::welcome::text(self),
        }
    }
}
