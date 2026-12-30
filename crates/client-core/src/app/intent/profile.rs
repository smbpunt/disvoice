//! Actions on the profile (F278 to F305): the change of nickname, the
//! status chosen in the menu of my avatar (F284), and the "Profile" tab of
//! the settings.

use std::path::PathBuf;

use disvoice_protocol::{LinkSite, ProfileLink, Status, UserId};

use crate::presence::AwayDelay;
use crate::servers::ServerId;

/// User action on the profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileIntent {
    /// Changes the nickname of `user` on `server`: mine, or another's for
    /// an admin (F278, F283); the server judges the rights and the
    /// uniqueness.
    SetNickname {
        /// Server of the profile.
        server: ServerId,
        /// Member renamed.
        user: UserId,
        /// Typed nickname, validated before leaving.
        nickname: String,
    },
    /// Close button of the line "Your nickname on {server} is now
    /// {nickname}." of this server (F283).
    DismissNicknameNote(ServerId),
    /// Click on my avatar of the bottom panel: opens or closes the status
    /// menu (F284).
    ToggleStatusMenu,
    /// Status chosen by hand, for all my servers at once (F284); the menu
    /// closes.
    ChooseStatus(Status),
    /// "Profile" tab: the connected server whose profile is shown (F304).
    ChooseServer(ServerId),
    /// "Profile" tab: saves the typed nickname, if it changed: Enter in
    /// its field, or the field left (F278, F376).
    SaveNickname,
    /// "Profile" tab: saves the typed tagline, trimmed, if it changed;
    /// empty, it is removed: Enter in its field, or the field left (F293,
    /// F376).
    SaveTagline,
    /// "Profile" tab: site of the link being typed (F294).
    ChooseSite(LinkSite),
    /// "Profile" tab: adds the typed link to the list, which is saved at
    /// once (F294, F376).
    AddLink,
    /// "Profile" tab: removes this link of my profile on this server from
    /// the list, which is saved at once (F376); its second press (F569).
    RemoveLink(ServerId, ProfileLink),
    /// "Profile" tab: file chosen in the system picker, to prepare (F297).
    PhotoChosen(PathBuf),
    /// "Profile" tab: sends the previewed picture (F298).
    SavePhoto,
    /// "Profile" tab: gives up the previewed picture; nothing is sent.
    CancelPhoto,
    /// "Profile" tab: « Retirer la photo ? » first (F302, F377).
    RemovePhoto,
    /// « Retirer » of the question: removes my picture.
    ConfirmRemovePhoto,
    /// « Annuler » of the question: nothing is sent.
    CancelRemovePhoto,
    /// "Profile" tab: checks or unchecks "Go away automatically" (F288).
    ToggleAutoAway,
    /// "Profile" tab: delay of the automatic absence (F288).
    SetAwayDelay(AwayDelay),
    /// "Profile" tab: reads my profile again after a failed reading.
    RetryProfile,
    /// "Profile" tab: checks or unchecks « Refuser les messages privés »
    /// on the chosen server (F339).
    ToggleRefuseDirect,
}
