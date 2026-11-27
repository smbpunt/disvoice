//! Application cliente sans interface : modèle d'écran pur (serveurs,
//! canaux, chat, formulaires, alertes), projection en [`AppView`] et moteur
//! qui le relie au gestionnaire de serveurs.
//!
//! Une interface graphique se contente de dessiner les [`AppView`] publiés
//! par [`AppHandle::views`] et de transmettre les actions de l'utilisateur
//! par [`AppHandle::send`]. Toute décision d'écran se prend ici.

mod command;
mod composer;
mod describe;
mod field_text;
mod form;
mod intent;
mod modal;
mod model;
mod runtime;
mod states;
mod text_field;
mod time;
mod view;

/// Identifiants du protocole présents dans les écrans.
pub use disvoice_protocol::{ChannelId, MessageId};
pub use intent::{Field, Intent};
pub use runtime::{AppConfig, AppHandle, LaunchError, launch};
pub use text_field::TextField;
pub use time::TimeZoneChoice;
pub use view::{
    AddServerView, AppView, ChannelGroup, ChannelItem, ChannelKindView, ChatView, ComposerView,
    ConnectionBadge, FieldView, FingerprintView, HistoryView, MainView, MessageView, ModalView,
    OfflineView, PasswordView, ServerItem, ServerView,
};
