use disvoice_protocol::{HistoryMode, Protection};

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures;
use crate::rights::HistoryFloor;
use crate::rights::channels::fixtures::open_channels;
use crate::rights::fixtures::{Rank, powers, standing_of};

const READER: u64 = 1;
const TARGET: u64 = 2;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// What someone of this rank learns of another, met so.
fn learns(reader: Rank, target: Rank, met: Met) -> Acquaintance {
    let reader = (user(READER), powers(reader));
    acquaintance(reader, (user(TARGET), powers(target)), met)
}

const IN_VOICE: Met = Met {
    in_voice: true,
    read: false,
};
const EVERYWHERE: [Met; 4] = [
    Met::NOWHERE,
    Met::READ,
    IN_VOICE,
    Met {
        in_voice: true,
        read: true,
    },
];

/// F602: whoever sees the members knows everybody, wherever they are.
#[test]
fn whoever_sees_the_members_knows_everybody() {
    for reader in [
        Rank::Admin,
        Rank::Member,
        Rank::With(ServerRight::SeeMembers),
    ] {
        for target in [Rank::Visitor, Rank::Member, Rank::Admin] {
            for met in EVERYWHERE {
                assert_eq!(learns(reader, target, met), Acquaintance::Known);
            }
        }
    }
}

/// F602: no role is an exception, only the right counts; whoever manages the
/// members without seeing them learns no more than a visitor (X204).
#[test]
fn the_others_know_only_the_staff_and_those_they_meet() {
    let blind = ServerRight::ALL
        .into_iter()
        .filter(|right| *right != ServerRight::SeeMembers)
        .map(Rank::With);
    for reader in blind.chain([Rank::Visitor]) {
        let of_member = EVERYWHERE.map(|met| learns(reader, Rank::Member, met));
        let expected = [
            Acquaintance::Stranger,
            Acquaintance::Named,
            Acquaintance::Present,
            Acquaintance::Present,
        ];
        assert_eq!(of_member, expected, "{reader:?}");
        for right in ServerRight::ALL {
            let staff = matches!(
                right,
                ServerRight::ModerateMessages
                    | ServerRight::ModerateVoice
                    | ServerRight::ManageMembers
            );
            let known = learns(reader, Rank::With(right), Met::NOWHERE);
            assert_eq!(known.is_known(), staff, "{reader:?} of {right:?}");
        }
        let admin = learns(reader, Rank::Admin, Met::NOWHERE);
        assert_eq!(admin, Acquaintance::Known);
    }
}

/// Everybody knows themselves; an identity nobody has is a stranger.
#[test]
fn oneself_is_known_and_nobody_is_a_stranger() {
    let me = (user(READER), powers(Rank::Visitor));
    assert_eq!(acquaintance(me, me, Met::NOWHERE), Acquaintance::Known);
    let nobody = (user(TARGET), Powers::NONE);
    assert_eq!(
        acquaintance(me, nobody, Met::NOWHERE),
        Acquaintance::Stranger
    );
}

/// The displayed role alone goes with a name.
#[test]
fn a_name_goes_with_one_role() {
    let standing = standing_of(Rank::Admin);
    assert!(standing.protections.as_slice().contains(&Protection::Admin));
    assert_eq!(Acquaintance::Stranger.standing(&standing), None);
    for known in [Acquaintance::Named, Acquaintance::Present] {
        let shown = known.standing(&standing).unwrap();
        assert_eq!(shown.roles.as_slice(), &standing.roles.as_slice()[..1]);
        assert!(shown.protections.as_slice().is_empty());
    }
    assert_eq!(Acquaintance::Known.standing(&standing), Some(standing));
}

/// Someone is read where their last message is readable: not in a channel that
/// one does not see, nor below the floor of the reader, nor in the conversation
/// of others.
#[test]
fn one_is_read_where_ones_last_message_is_readable() {
    let channel = |id| ChannelId::new(id).unwrap();
    let message = |id| MessageId::new(id).unwrap();
    let text = disvoice_protocol::ChannelType::Text;
    let since = fixtures::with_history(OwnSettings::default(), HistoryMode::SinceJoin);
    let whole = fixtures::with_history(OwnSettings::default(), HistoryMode::Full);
    let channels = open_channels(vec![
        fixtures::channel(1, text, whole),
        fixtures::channel(2, text, fixtures::reserved()),
        fixtures::channel(3, text, since),
    ]);
    let reader = (user(READER), Viewer::new(powers(Rank::Visitor)));
    let read = |traces: &Traces| {
        traces.are_read_by(reader, |id| {
            let policy = channels.policy(id)?;
            Some(policy.reached(Some(HistoryFloor::new(5))))
        })
    };
    let at = |place, id| Traces {
        messages: vec![(channel(place), message(id))],
        ..Traces::default()
    };
    assert!(read(&at(1, 1)), "the whole history is read");
    assert!(!read(&at(2, 9)), "reserved");
    assert!(!read(&at(3, 5)), "before the access");
    assert!(read(&at(3, 6)));
    assert!(!read(&at(4, 9)), "no such channel");
    assert!(!read(&Traces::default()));
    let with = |users: &[u64]| Traces {
        correspondents: users.iter().copied().map(user).collect(),
        ..Traces::default()
    };
    assert!(read(&with(&[READER, 7])));
    assert!(!read(&with(&[7, 8])), "the conversation of others");
}

/// The company of someone is whom they see in voice.
#[test]
fn company_is_met_in_voice() {
    let company = Company::of([user(TARGET)]);
    assert_eq!(company.meets(user(TARGET)), IN_VOICE);
    assert_eq!(company.meets(user(7)), Met::NOWHERE);
}
