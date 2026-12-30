//! "Members" tab of the admin menu (F41): ban being prepared and the pure
//! rules of its duration.

use disvoice_protocol::{BanDuration, BanSeconds, UserId};

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::focus::{BanEntry, Form};
use super::super::super::intent::BanChoice;
use crate::i18n::{AdminLabel, Translated};

/// Ban being prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BanDraft {
    pub(crate) user: UserId,
    pub(crate) choice: BanChoice,
    pub(crate) custom: FieldText,
    pub(crate) error: Option<Translated>,
}

/// State of the tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MembersPanel {
    pub(crate) ban: Option<BanDraft>,
}

impl MembersPanel {
    /// Prepares the ban of a user.
    pub(super) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.ban = Some(BanDraft {
            user,
            choice: BanChoice::Day,
            custom: FieldText::written("", revisions),
            error: None,
        });
    }

    /// Form of the tab, for the keyboard (F71).
    pub(super) fn form(&self) -> Form {
        Form::AdminMembers(match &self.ban {
            Some(ban) if ban.choice == BanChoice::Custom => BanEntry::Shown,
            Some(_) | None => BanEntry::Hidden,
        })
    }
}

/// Duration of the chosen ban (F41).
pub(crate) fn ban_duration(choice: BanChoice, custom: &str) -> Result<BanDuration, AdminLabel> {
    let seconds = match choice {
        BanChoice::Permanent => return Ok(BanDuration::Permanent),
        BanChoice::Hour => 3_600,
        BanChoice::Day => 86_400,
        BanChoice::Week => 7 * 86_400,
        BanChoice::Month => 30 * 86_400,
        BanChoice::Custom => parse_duration(custom)?,
    };
    BanSeconds::new(seconds)
        .map(|seconds| BanDuration::Temporary { seconds })
        .map_err(|_| AdminLabel::DurationTooLong)
}

/// Duration typed: a number followed by `m` (minutes), `h` (hours), `j` or `d`
/// (days), for example "45m", "2h", "3j" or "3d".
pub(crate) fn parse_duration(text: &str) -> Result<u64, AdminLabel> {
    let invalid = || AdminLabel::DurationInvalid;
    let text = text.trim().to_lowercase();
    let unit = text.chars().last().ok_or_else(invalid)?;
    let factor = match unit {
        'm' => 60,
        'h' => 3_600,
        'j' | 'd' => 86_400,
        _ => return Err(invalid()),
    };
    let count: u64 = text[..text.len() - unit.len_utf8()]
        .trim()
        .parse()
        .map_err(|_| invalid())?;
    match count.checked_mul(factor) {
        Some(0) | None => Err(invalid()),
        Some(seconds) => Ok(seconds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F41: permanent, proposed or typed duration.
    #[test]
    fn ban_durations() {
        assert_eq!(
            ban_duration(BanChoice::Permanent, ""),
            Ok(BanDuration::Permanent)
        );
        let hour = BanDuration::Temporary {
            seconds: BanSeconds::new(3_600).unwrap(),
        };
        assert_eq!(ban_duration(BanChoice::Hour, "ignoré"), Ok(hour));
        assert_eq!(ban_duration(BanChoice::Custom, " 60M "), Ok(hour));
        assert_eq!(parse_duration("3j"), Ok(3 * 86_400));
        assert_eq!(parse_duration("3d"), Ok(3 * 86_400));
        assert_eq!(parse_duration("2h"), Ok(7_200));
        for bad in ["", "h", "0h", "2", "deux h", "5s"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
        assert!(ban_duration(BanChoice::Custom, "5000j").is_err());
    }
}
