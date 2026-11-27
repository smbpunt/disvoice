//! Authentification : signature du défi, mot de passe serveur, identité et
//! pseudo, jeton admin, limite de tentatives par IP.

pub(crate) mod admin_token;
pub(crate) mod limiter;
pub(crate) mod login;
pub(crate) mod password;
pub(crate) mod signature;
