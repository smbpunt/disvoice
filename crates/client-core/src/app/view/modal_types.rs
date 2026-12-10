//! Fenêtres bloquantes affichées, déjà calculées : ajout d'un serveur,
//! alertes d'empreinte, mot de passe redemandé, retrait à confirmer.

use super::FieldView;
use super::panel_types::{AdminView, SettingsView, TokenView, UserCardView};

/// Fenêtre bloquante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalView {
    /// Formulaire d'ajout d'un serveur (F01). Boxed: its four fields make
    /// it far larger than the other variants.
    AddServer(Box<AddServerView>),
    /// Alerte : le certificat du serveur a changé.
    Fingerprint(FingerprintView),
    /// Alerte : le lien d'invitation d'un serveur de la liste porte une
    /// autre empreinte que celle connue, qui est gardée (F107).
    InviteMismatch(FingerprintView),
    /// Mot de passe du serveur redemandé.
    Password(PasswordView),
    /// Retrait d'un serveur à confirmer (F70).
    RemoveServer(RemoveServerView),
    /// Page de réglages à onglets, en plein écran (F61).
    Settings(Box<SettingsView>),
    /// Menu d'administration (F13, F26, F40, F41).
    Admin(Box<AdminView>),
    /// Jeton admin du premier démarrage (F42).
    AdminToken(TokenView),
    /// Fiche d'un utilisateur : volume local (F24).
    User(UserCardView),
}

/// Formulaire d'ajout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddServerView {
    /// Hôte.
    pub host: FieldView,
    /// Port.
    pub port: FieldView,
    /// Pseudo.
    pub nickname: FieldView,
    /// Mot de passe facultatif.
    pub password: FieldView,
    /// Erreur sous l'hôte.
    pub host_error: Option<String>,
    /// Erreur sous le port.
    pub port_error: Option<String>,
    /// Erreur sous le pseudo.
    pub nickname_error: Option<String>,
    /// Erreur sous le mot de passe.
    pub password_error: Option<String>,
    /// Refus du serveur ou échec de connexion.
    pub error: Option<String>,
    /// Connexion en cours : saisie verrouillée.
    pub busy: bool,
    /// Lien d'invitation qui a rempli l'adresse (F105, F107).
    pub invite: Option<InviteView>,
}

/// Lien d'invitation à confirmer : serveur et empreinte épinglée à l'ajout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteView {
    /// Adresse du serveur, raccourcie par le début si elle est longue :
    /// la fin du nom (le domaine réel) reste visible.
    pub server: String,
    /// Empreinte du certificat.
    pub fingerprint: String,
}

/// Alerte d'empreinte, à la SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintView {
    /// Adresse du serveur, raccourcie par le début si elle est longue.
    pub address: String,
    /// Empreinte mémorisée à la première connexion.
    pub expected: String,
    /// Empreinte présentée maintenant.
    pub presented: String,
}

/// Mot de passe redemandé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordView {
    /// Adresse du serveur.
    pub address: String,
    /// Pourquoi il est demandé : aucun mot de passe saisi (F66), ou faux.
    pub reason: String,
    /// Mot de passe.
    pub password: FieldView,
    /// Erreur de saisie.
    pub error: Option<String>,
}

/// Retrait d'un serveur à confirmer (F70).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveServerView {
    /// Question posée.
    pub question: String,
}
