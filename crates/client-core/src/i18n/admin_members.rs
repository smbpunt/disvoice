//! "Members" tab of the administration (F584 to F586): its groups, its
//! search, the end of a ban and the last time a member was seen.

use crate::app::ShownMembers;

use super::{Lang, en, fr};

/// Group of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberGroup {
    /// Seen connected.
    Online,
    /// Not seen connected.
    Offline,
    /// Banned, whether they came or not.
    Banned,
}

/// Label of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembersLabel {
    /// A group whose number is not known yet.
    Group(MemberGroup),
    /// Prompt of the search.
    Search,
    /// Tooltip of the cross that empties the search.
    ClearSearch,
    /// A list on its way.
    Loading,
    /// Next page of a group.
    More,
    /// The lists were refused or lost.
    Retry,
    /// Nobody answers the search.
    NoMatch,
    /// Nobody is offline.
    NobodyOffline,
    /// Among the visitors, nobody is offline.
    NoVisitorOffline,
    /// Everyone, or the visitors alone, their number not known yet (F616).
    Filter(ShownMembers),
    /// On my own row.
    You,
    /// Tooltip of the "+" that gives a role.
    AddRole,
    /// Button that opens the choice of a ban, for its tooltip.
    Ban,
    /// Button that lifts a ban.
    LiftBan,
    /// A ban without end.
    Forever,
    /// Why the last admin keeps their role.
    LastAdmin,
}

impl MembersLabel {
    /// Text in the given language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::admin_members::label(self),
            Lang::En => en::admin_members::label(self),
        }
    }
}

/// How long ago a member was seen, in the largest unit that fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    /// Less than a minute.
    Now,
    /// Minutes, up to an hour.
    Minutes(i64),
    /// Hours, within the day.
    Hours(i64),
    /// The day before.
    Yesterday,
    /// Days, up to a week.
    Days(i64),
    /// Weeks, up to a month.
    Weeks(i64),
    /// Months, up to a year.
    Months(i64),
    /// Years.
    Years(i64),
}

/// Sentence of the tab, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembersText {
    /// A group and its number.
    Group(MemberGroup, u64),
    /// Everyone, or the visitors alone, and their number (F616).
    Filter(ShownMembers, u64),
    /// Tooltip of the cross of this role.
    TakeRole(String),
    /// Last time a member was seen (F586).
    Seen(Ago),
    /// End of a ban, as a date.
    Until(String),
    /// An identity that never came, by the start of its key.
    Key(String),
    /// The lists could not be read, and why.
    LoadFailed(String),
}

impl MembersText {
    /// Text in the given language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::admin_members::text(self),
            Lang::En => en::admin_members::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F586: the words of the requirement, in both languages, singular and
    /// plural.
    #[test]
    fn last_time_seen_in_words() {
        let cases = [
            (Ago::Now, "à l'instant", "just now"),
            (Ago::Minutes(1), "il y a 1 minute", "1 minute ago"),
            (Ago::Minutes(5), "il y a 5 minutes", "5 minutes ago"),
            (Ago::Hours(1), "il y a 1 heure", "1 hour ago"),
            (Ago::Hours(2), "il y a 2 heures", "2 hours ago"),
            (Ago::Yesterday, "hier", "yesterday"),
            (Ago::Days(3), "il y a 3 jours", "3 days ago"),
            (Ago::Weeks(1), "il y a 1 semaine", "1 week ago"),
            (Ago::Weeks(3), "il y a 3 semaines", "3 weeks ago"),
            (Ago::Months(1), "il y a 1 mois", "1 month ago"),
            (Ago::Months(4), "il y a 4 mois", "4 months ago"),
            (Ago::Years(1), "il y a 1 an", "1 year ago"),
            (Ago::Years(2), "il y a 2 ans", "2 years ago"),
        ];
        for (ago, french, english) in cases {
            assert_eq!(MembersText::Seen(ago).text(Lang::Fr), french);
            assert_eq!(MembersText::Seen(ago).text(Lang::En), english);
        }
    }

    #[test]
    fn a_group_says_its_number_once_known() {
        let group = MemberGroup::Offline;
        assert_eq!(MembersLabel::Group(group).text(Lang::Fr), "Hors ligne");
        let counted = MembersText::Group(group, 12);
        assert_eq!(counted.text(Lang::Fr), "Hors ligne · 12");
        assert_eq!(counted.text(Lang::En), "Offline · 12");
    }
}
