//! Actions of the "Members" tab of the admin menu (F41).

use disvoice_protocol::{PublicKey, RoleId, UserId};

/// Whom the tab shows (F616).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownMembers {
    /// Everyone.
    Everyone,
    /// Those whom nobody gave a role.
    Visitors,
}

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
    /// Those of them who were given no role (F616).
    Visitors,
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
    /// Gives a role to a member, by the "+" of their row (F616).
    GiveRole(UserId, RoleId),
    /// Takes a role away from a member, by the cross of its pill (F616).
    TakeRole(UserId, RoleId),
    /// Shows everyone, or the visitors alone.
    Filter(ShownMembers),
    /// Next page of a list.
    SeeMore(MemberList),
    /// Empties the search.
    ClearSearch,
    /// Reads again the lists that were refused or lost.
    Retry,
}
