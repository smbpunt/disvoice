//! Two presses to lose something (F569, F570): the first one arms its
//! target, the second one confirms it. Only one target waits in the whole
//! application, named by its identifier. The rule reads no clock: the time
//! comes as a parameter.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AvatarId, ChannelId, GifId, MessageId, PlaybackMedia, PreviewDomain, ProfileLink, RoleId,
    Tagline, ThemeId, UserId,
};

use super::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminRoleIntent, AdminServerIntent,
    AdminTarget, CardTarget, DirectIntent, DomainList, GifIntent, Intent, LibraryIntent,
    LinkPreviewIntent, MemberCardIntent, ParticipantIntent, PlaybackOrder, ProfileIntent,
    QueueOrder, ServerPhotoIntent, ServerThemeIntent, ThemeIntent,
};
use super::library::FolderId;
use super::themes::library::ImportedId;
use crate::servers::ServerId;

/// Least time between the two presses: a double click confirms nothing.
const NOT_BEFORE: Duration = Duration::from_millis(500);

/// How long a target waits for its second press.
const WAITS_FOR: Duration = Duration::from_secs(4);

/// What a trash, a menu entry or a named button takes away. Every place
/// that asks twice has its variant here. What another can replace (a picture,
/// a tagline) is named with its value: the new one was not asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArmTarget {
    /// A folder of "Your servers"; its servers stay (F176).
    Folder(FolderId),
    /// A link of my profile on this server (F376).
    ProfileLink(ServerId, ProfileLink),
    /// A category, whose channels stay, or a channel with its history
    /// (F574, F580).
    Place(ServerId, AdminTarget),
    /// A role created by the admins; what descends from it goes to its parent
    /// (F596).
    Role(ServerId, RoleId),
    /// A GIF of the library; the messages already sent keep it (F588).
    Gif(ServerId, GifId),
    /// The connection of a member, from their row of the administration (F585).
    Kick(ServerId, UserId),
    /// A message, from its menu (F34, F226).
    Message(ServerId, ChannelId, MessageId),
    /// The preview of the link of a message, from the same menu (F394).
    Preview(ServerId, ChannelId, MessageId),
    /// A participant of a group, from their menu (F380).
    Participant(ServerId, ChannelId, UserId),
    /// This picture of mine on this server (F302).
    MyPhoto(ServerId, AvatarId),
    /// This picture of this server (F362).
    ServerPhoto(ServerId, AvatarId),
    /// A theme imported on this machine (F504).
    ImportedTheme(ImportedId),
    /// What waits in this queue (F562).
    Queue(ServerId, ChannelId, PlaybackMedia),
    /// What plays in this queue, and what waits (F562).
    Playback(ServerId, ChannelId, PlaybackMedia),
    /// What the card of this member offers an admin to take away.
    Card(CardTarget, CardLoss),
    /// The password of a server, erased when it is made public (F570).
    Password(ServerId),
    /// A domain of a list of the link previews (F574).
    Domain(ServerId, DomainList, PreviewDomain),
    /// The theme of a server, named: another one was not asked about (F506).
    ServerTheme(ServerId, ThemeId),
}

/// What an admin takes away from the card of a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardLoss {
    /// Their connection (F310).
    Kick,
    /// This picture (F302).
    Photo(AvatarId),
    /// This tagline (F296).
    Tagline(Tagline),
    /// This link (F296).
    Link(ProfileLink),
}

impl ArmTarget {
    /// A link of my profile, for the tests of the interface, which name no
    /// server.
    #[cfg(feature = "test-support")]
    pub fn for_interface_tests(link: ProfileLink) -> Self {
        Self::ProfileLink(ServerId(0), link)
    }

    /// The action the second press does: the first one is possible only
    /// where this one is.
    pub(crate) fn confirmed(&self) -> Intent {
        match self {
            Self::Folder(folder) => Intent::Library(LibraryIntent::DeleteFolder(*folder)),
            Self::ProfileLink(server, link) => {
                Intent::Profile(ProfileIntent::RemoveLink(*server, link.clone()))
            }
            Self::Place(_, target) => {
                Intent::Admin(AdminIntent::Channels(AdminChannelIntent::Delete(*target)))
            }
            Self::Role(_, role) => {
                Intent::Admin(AdminIntent::Roles(AdminRoleIntent::Delete(*role)))
            }
            Self::Gif(_, gif) => Intent::Gifs(GifIntent::Remove(gif.clone())),
            Self::Kick(_, user) => {
                Intent::Admin(AdminIntent::Members(AdminMemberIntent::Kick(*user)))
            }
            Self::Message(_, _, message) => Intent::DeleteMessage(*message),
            Self::Preview(_, _, message) => {
                Intent::LinkPreview(LinkPreviewIntent::Remove(*message))
            }
            Self::Participant(_, channel, user) => Intent::Direct(DirectIntent::Participant(
                ParticipantIntent::Remove(*channel, *user),
            )),
            Self::MyPhoto(..) => Intent::Profile(ProfileIntent::RemovePhoto),
            Self::ServerPhoto(..) => Intent::ServerPhoto(ServerPhotoIntent::Remove),
            Self::ImportedTheme(theme) => Intent::Theme(ThemeIntent::Remove(*theme)),
            Self::Queue(server, channel, media) => {
                whole((*server, *channel), *media, QueueOrder::Clear)
            }
            Self::Playback(server, channel, media) => {
                whole((*server, *channel), *media, QueueOrder::Stop)
            }
            Self::Card(_, loss) => Intent::MemberCard(match loss {
                CardLoss::Kick => MemberCardIntent::Kick,
                CardLoss::Photo(_) => MemberCardIntent::RemoveAvatar,
                CardLoss::Tagline(_) => MemberCardIntent::ClearTagline,
                CardLoss::Link(link) => MemberCardIntent::RemoveLink(link.clone()),
            }),
            Self::Password(_) => Intent::Admin(AdminIntent::Server(AdminServerIntent::MakePublic)),
            Self::Domain(_, list, domain) => {
                Intent::LinkPreview(LinkPreviewIntent::RemoveDomain(*list, domain.clone()))
            }
            Self::ServerTheme(..) => Intent::ServerTheme(ServerThemeIntent::Remove),
        }
    }
}

/// An order on a whole queue.
fn whole(
    (server, channel): (ServerId, ChannelId),
    media: PlaybackMedia,
    order: QueueOrder,
) -> Intent {
    Intent::PlaybackOrder(server, channel, PlaybackOrder::Whole(media, order))
}

/// What a press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    /// The target now waits for a second press.
    Armed,
    /// Too close to the first one: it does not count, the target waits on.
    TooSoon,
    /// The second press: nothing waits any more.
    Confirmed,
}

/// The target that waits, and since when.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Arming(Option<(ArmTarget, Instant)>);

impl Arming {
    /// A press on `target`; another one that waited is given up.
    pub(crate) fn press(&mut self, target: ArmTarget, now: Instant) -> Press {
        match &self.0 {
            Some((armed, since)) if *armed == target => {
                let elapsed = now.saturating_duration_since(*since);
                if elapsed < NOT_BEFORE {
                    return Press::TooSoon;
                }
                if elapsed < WAITS_FOR {
                    self.0 = None;
                    return Press::Confirmed;
                }
            }
            Some(_) | None => {}
        }
        self.0 = Some((target, now));
        Press::Armed
    }

    /// The target that waits at `now`.
    pub(crate) fn target(&self, now: Instant) -> Option<&ArmTarget> {
        let (target, since) = self.0.as_ref()?;
        (now.saturating_duration_since(*since) < WAITS_FOR).then_some(target)
    }

    /// Time left before the target goes back to normal.
    pub(crate) fn ends_in(&self, now: Instant) -> Option<Duration> {
        let (_, since) = self.0.as_ref()?;
        WAITS_FOR
            .checked_sub(now.saturating_duration_since(*since))
            .filter(|left| !left.is_zero())
    }

    /// Nothing waits any more; `true` if something did at `now`.
    pub(crate) fn give_up(&mut self, now: Instant) -> bool {
        let waited = self.target(now).is_some();
        self.0 = None;
        waited
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{LinkHandle, LinkSite};

    use super::*;

    fn link(handle: &str) -> ArmTarget {
        ArmTarget::ProfileLink(
            ServerId(1),
            ProfileLink {
                site: LinkSite::Github,
                handle: LinkHandle::new(handle).unwrap(),
            },
        )
    }

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    /// F569: a second press at 499 ms does not count and leaves it waiting;
    /// at 500 ms it confirms.
    #[test]
    fn the_second_press_counts_from_500_ms() {
        let start = Instant::now();
        let mut arming = Arming::default();
        assert_eq!(arming.press(link("a"), start), Press::Armed);
        assert_eq!(arming.press(link("a"), after(start, 499)), Press::TooSoon);
        assert_eq!(arming.target(after(start, 499)), Some(&link("a")));
        assert_eq!(arming.press(link("a"), after(start, 500)), Press::Confirmed);
        assert_eq!(arming.target(after(start, 500)), None);
        assert_eq!(arming.press(link("a"), after(start, 501)), Press::Armed);
    }

    /// F569: back to normal after 4 s; a press then starts over.
    #[test]
    fn it_waits_four_seconds() {
        let start = Instant::now();
        let mut arming = Arming::default();
        arming.press(link("a"), start);
        assert_eq!(arming.ends_in(start), Some(WAITS_FOR));
        assert_eq!(
            arming.ends_in(after(start, 3_999)),
            Some(Duration::from_millis(1))
        );
        assert_eq!(arming.target(after(start, 3_999)), Some(&link("a")));
        assert_eq!(arming.target(after(start, 4_000)), None);
        assert_eq!(arming.ends_in(after(start, 4_000)), None);
        assert!(!arming.clone().give_up(after(start, 4_000)));
        let mut late = arming.clone();
        assert_eq!(late.press(link("a"), after(start, 4_000)), Press::Armed);
        assert_eq!(
            arming.press(link("a"), after(start, 3_999)),
            Press::Confirmed
        );
    }

    /// A press that comes too soon does not make the target wait longer.
    #[test]
    fn a_press_too_soon_does_not_start_the_wait_again() {
        let start = Instant::now();
        let mut arming = Arming::default();
        arming.press(link("a"), start);
        arming.press(link("a"), after(start, 400));
        assert_eq!(arming.press(link("a"), after(start, 500)), Press::Confirmed);
    }

    /// F569: only one target waits; the other one starts from its own press.
    #[test]
    fn another_target_takes_the_place() {
        let start = Instant::now();
        let mut arming = Arming::default();
        arming.press(link("a"), start);
        assert_eq!(arming.press(link("b"), after(start, 1_000)), Press::Armed);
        assert_eq!(arming.target(after(start, 1_000)), Some(&link("b")));
        assert_eq!(arming.press(link("a"), after(start, 2_000)), Press::Armed);
        assert!(arming.give_up(after(start, 2_001)));
        assert_eq!(arming.target(after(start, 2_001)), None);
    }
}
