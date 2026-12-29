//! Blocking windows displayed, already computed: adding a server,
//! fingerprint alerts, password asked again, removal to confirm.

use super::FieldView;
use super::admin_types::AdminView;
use super::member_card::MemberCardView;
use super::panel_types::{SettingsView, TokenView};

/// Blocking window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalView {
    /// Form to add a server (F01). Boxed: its four fields make
    /// it far larger than the other variants.
    AddServer(Box<AddServerView>),
    /// Alert: the server's certificate changed.
    Fingerprint(FingerprintView),
    /// Alert: the invitation link of a server of the list carries a
    /// different fingerprint from the known one, which is kept (F107).
    InviteMismatch(FingerprintView),
    /// Server password asked again.
    Password(PasswordView),
    /// Removal of a server to confirm (F70).
    RemoveServer(RemoveServerView),
    /// Tabbed settings page, fullscreen (F61).
    Settings(Box<SettingsView>),
    /// Administration menu (F13, F26, F40, F41).
    Admin(Box<AdminView>),
    /// First-start admin token (F42).
    AdminToken(TokenView),
    /// Card of a member, floating near the click (F306).
    MemberCard(Box<MemberCardView>),
    /// Card of the music of a voice channel, floating near the click (F527).
    MusicCard(Box<super::FloatingMusicView>),
    /// The member picker (F321).
    MemberPicker(Box<super::MemberPickerView>),
    /// The name of a group (F318).
    GroupName(super::GroupNameView),
    /// "Leave this group?" (F319).
    LeaveGroup(super::LeaveGroupView),
    /// "Remove {nickname} from the group?" (F380).
    RemoveParticipant(super::RemoveParticipantView),
    /// The picture of the server, for an admin (F361, F362, F377).
    ServerPhoto(Box<super::ServerPhotoView>),
    /// "Open this link in your browser?" of a preview (F387).
    OpenLink(super::LinkWarningView),
    /// Before YouTube is contacted for the first time (F531).
    WatchAgreement(super::WatchAgreementView),
}

/// Add form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddServerView {
    /// Host.
    pub host: FieldView,
    /// Port.
    pub port: FieldView,
    /// Pseudo.
    pub nickname: FieldView,
    /// Mot de passe facultatif.
    pub password: FieldView,
    /// Error under the host.
    pub host_error: Option<String>,
    /// Error under the port.
    pub port_error: Option<String>,
    /// Error under the nickname.
    pub nickname_error: Option<String>,
    /// Error under the password.
    pub password_error: Option<String>,
    /// Server refusal or connection failure.
    pub error: Option<String>,
    /// Connection in progress: input locked.
    pub busy: bool,
    /// Invitation link that filled in the address (F105, F107).
    pub invite: Option<InviteView>,
}

/// Invitation link to confirm: server and fingerprint pinned on adding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteView {
    /// Server address, shortened from the start if long:
    /// the end of the name (the real domain) stays visible.
    pub server: String,
    /// Certificate fingerprint.
    pub fingerprint: String,
}

/// Fingerprint alert, SSH style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintView {
    /// Server address, shortened from the start if long.
    pub address: String,
    /// Fingerprint memorized at the first connection.
    pub expected: String,
    /// Fingerprint presented now.
    pub presented: String,
}

/// Password asked again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordView {
    /// Server address.
    pub address: String,
    /// Why it is asked: no password typed (F66), or wrong.
    pub reason: String,
    /// Mot de passe.
    pub password: FieldView,
    /// Erreur de saisie.
    pub error: Option<String>,
}

/// Removal of a server to confirm (F70).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveServerView {
    /// Question asked.
    pub question: String,
}
