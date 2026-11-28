//! Application cliente sans interface : modèle d'écran pur (serveurs,
//! canaux, chat, formulaires, alertes, vocal, réglages audio, identité,
//! administration), projection en [`AppView`] et moteur qui le relie au
//! gestionnaire de serveurs et à la chaîne audio.
//!
//! Une interface graphique se contente de dessiner les [`AppView`] publiés
//! par [`AppHandle::views`] et de transmettre les actions de l'utilisateur
//! par [`AppHandle::send`]. Toute décision d'écran se prend ici.

mod audio_prefs;
mod command;
mod composer;
mod describe;
mod field_text;
mod form;
mod intent;
mod log_view;
mod modal;
mod model;
mod panels;
mod runtime;
mod sliders;
mod states;
mod text_field;
mod time;
mod view;

/// Identifiants et valeurs du protocole présents dans les écrans.
pub use disvoice_protocol::{CategoryId, ChannelId, MessageId, Role, UserId};
pub use intent::{
    AdminIntent, AdminTab, AdminTarget, BanChoice, Field, Intent, LogLevelFilter, SettingsTab,
    Slider, Step,
};
pub use log_view::{LogLevel, LogLine};
pub use runtime::{AppConfig, AppHandle, LaunchError, launch};
pub use text_field::TextField;
pub use time::TimeZoneChoice;
pub use view::{
    AddServerView, AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, AppView,
    AudioView, BanOption, BanView, ChannelGroup, ChannelItem, ChannelKindView, ChatView,
    ComposerView, ConnectionBadge, ControlsView, DeviceOption, DevicesView, FieldView,
    FingerprintView, HistoryView, IdentityView, LevelView, LogsView, MainView, MessageView,
    ModalView, OfflineView, ParentOption, ParticipantView, PasswordView, RoleChange, ServerItem,
    ServerMenuItem, ServerView, SettingsView, SliderView, TokenView, UserCardView, VoiceBarView,
    VoiceLinkView,
};
