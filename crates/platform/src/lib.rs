//! Code propre à chaque système (F129) : touche de push-to-talk et
//! raccourcis globaux ([`input`]), schéma d'URL `disvoice://` et instance unique ([`url`]),
//! et, avec la feature `share`, partage d'écran (`share` : sélecteur,
//! capture, son, encodeur et décodeur vidéo). Sous macOS seulement,
//! déplacement de la fenêtre par sa barre de titre dessinée (`window`).
//!
//! Un fichier par système (`macos`, `windows`) et une implémentation
//! « indisponible » pour les autres : le client Linux n'est pas développé,
//! mais il compile et signale ces fonctions indisponibles. Le contrat de
//! la touche ([`InputListener`](disvoice_client_core::InputListener)), son
//! faux de test et l'analyse du lien vivent dans `disvoice-client-core`.
//! Ici ne restent que les appels au système et la traduction pure de ses
//! codes (table des touches, effet d'un événement reçu), testée sans
//! matériel. Seul endroit du workspace où `unsafe` est permis, chaque bloc
//! justifié par un commentaire `SAFETY`.

#![warn(missing_docs)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod input;
#[cfg(feature = "share")]
pub mod share;
pub mod url;
#[cfg(target_os = "macos")]
pub mod window;
