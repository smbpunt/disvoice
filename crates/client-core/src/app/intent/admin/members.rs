//! Actions of the "Members" tab of the admin menu (F41).

use disvoice_protocol::{Role, UserId};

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

/// Action of the "Members" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminMemberIntent {
    /// Kicks a user, after confirmation.
    Kick(UserId),
    /// Opens the choice of a user's ban duration.
    StartBan(UserId),
    /// Chooses the duration of the ban in progress.
    SelectBan(BanChoice),
    /// Validates the ban in progress.
    ConfirmBan,
    /// Promotes or demotes a user.
    SetRole(UserId, Role),
}
