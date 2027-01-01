//! Réglages du serveur, d'une catégorie ou d'un canal, en français.

use crate::i18n::scope_settings::{Above, ScopeLabel, ScopeText};

pub(crate) fn label(label: ScopeLabel) -> &'static str {
    match label {
        ScopeLabel::AllChannels => "Tous les canaux",
        ScopeLabel::Starting => "Réglages de départ du serveur",
        ScopeLabel::ServerGear => "Réglages de tous les canaux",
        ScopeLabel::CategoryGear => "Réglages de la catégorie",
        ScopeLabel::Who => "Qui peut ?",
        ScopeLabel::Others => "Autres réglages",
        ScopeLabel::AdminsAlways => "Un admin peut toujours tout faire.",
        ScopeLabel::Reading => "Lecture des réglages…",
        ScopeLabel::FromServer => "serveur",
        ScopeLabel::GiveBack(Above::Category) => "Reprendre la valeur de la catégorie",
        ScopeLabel::GiveBack(Above::Server) => "Reprendre la valeur du serveur",
        ScopeLabel::GiveAllBack(Above::Category) => "Tout reprendre de la catégorie",
        ScopeLabel::GiveAllBack(Above::Server) => "Tout reprendre du serveur",
    }
}

pub(crate) fn text(text: &ScopeText) -> String {
    match text {
        ScopeText::As(Above::Category, value) => format!("Comme la catégorie ({value})"),
        ScopeText::As(Above::Server, value) => format!("Comme le serveur ({value})"),
        ScopeText::RoleAnd(role, others) => format!("{role} +{others}"),
        ScopeText::AlsoRightsOf(role) => format!("a aussi les droits de {role}"),
        ScopeText::Except(channel) => format!("Sauf {channel}"),
        ScopeText::ExceptSeveral(count) => format!("Sauf {count} canaux"),
        ScopeText::GearWithOwn(gear, 1) => format!("{gear} (1 valeur propre)"),
        ScopeText::GearWithOwn(gear, count) => format!("{gear} ({count} valeurs propres)"),
        ScopeText::Failed(reason) => format!("Les réglages n'ont pas pu être lus : {reason}"),
    }
}
