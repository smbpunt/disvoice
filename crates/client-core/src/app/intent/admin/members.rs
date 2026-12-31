//! Actions of the "Members" tab of the admin menu (F41).

use disvoice_protocol::{PublicKey, UserId};

use crate::state::Role;

/// Ban duration offered (F41).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BanChoice {
    /// One hour.
    Hour,
    /// One day.
    Day,
    /// One week.
    Week,
    /// Thirty days.
    Month,
    /// Duration typed in [`Field::BanDuration`](crate::app::Field::BanDuration).
    Custom,
    /// Permanent.
    Permanent,
}

impl BanChoice {
    /// All the choices, in display order.
    pub const ALL: [BanChoice; 6] = [
        BanChoice::Hour,
        BanChoice::Day,
        BanChoice::Week,
        BanChoice::Month,
        BanChoice::Custom,
        BanChoice::Permanent,
    ];
}

/// List of the tab that the server gives page after page (F584).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberList {
    /// Those not seen connected.
    Offline,
    /// The banned, whether they came or not.
    Bans,
}

/// Action of the "Members" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminMemberIntent {
    /// Kicks a user: the second press of its icon (F585).
    Kick(UserId),
    /// Opens the choice of a user's ban duration, under their row.
    StartBan(UserId),
    /// Chooses the duration of the ban in progress.
    SelectBan(BanChoice),
    /// Gives up the ban in progress.
    CancelBan,
    /// Validates the ban in progress.
    ConfirmBan,
    /// Lifts the ban of this identity.
    LiftBan(PublicKey),
    /// Promotes or demotes a user.
    SetRole(UserId, Role),
    /// Next page of a list.
    SeeMore(MemberList),
    /// Empties the search.
    ClearSearch,
    /// Reads again the lists that were refused or lost.
    Retry,
}
