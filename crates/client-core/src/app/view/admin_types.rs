//! Administration page (F40, F575), as the interface draws it; what a tab shows is
//! described by its module.

use super::admin::{AdminChannelsView, AdminMembersView, AdminServerView};
use super::member_card::MemberCardView;
use crate::app::intent::AdminTab;

/// Administration menu (F13, F26, F40, F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminView {
    /// Name of the administered server.
    pub title: String,
    /// "Reconnecting…", while the server is away: the commands are dimmed and
    /// do nothing (F579).
    pub waiting: Option<String>,
    /// Voice channel I am in, with its server when it is another one (F577).
    pub voice: Option<String>,
    /// Card of a member over the page (F587).
    pub card: Option<Box<MemberCardView>>,
    /// Displayed tab.
    pub tab: AdminTab,
    /// Server refusal or input error.
    pub error: Option<String>,
    /// Confirmation requested before a destructive action.
    pub confirm: Option<String>,
    /// "Channels" tab.
    pub channels: AdminChannelsView,
    /// "Members" tab.
    pub members: AdminMembersView,
    /// "Server" tab.
    pub server: AdminServerView,
    /// "GIF" tab, when it is shown (F251, F252).
    pub gifs: Option<super::gif_types::AdminGifsView>,
    /// "Storage" tab, when displayed (F255).
    pub storage: Option<super::StorageView>,
    /// Deletion shown before its confirmation (F256, F258).
    pub removal: Option<super::RemovalView>,
    /// Retention choice open for a channel (F258).
    pub retention: Option<super::RetentionEditView>,
    /// "Link previews" tab, when displayed (F398 to F400).
    pub link_previews: Option<super::AdminPreviewsView>,
    /// "Theme" tab, when displayed (F506).
    pub theme: Option<super::AdminThemeView>,
}
