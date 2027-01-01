//! What one does against someone (F594, F598, F600). A single function decides
//! it, [`Roles::act_on`], in one order: the right of whoever acts, oneself, the
//! target if one sees it (F602), its rank, then where it is. In another order, an
//! invisible admin would answer otherwise than a connected one.
//!
//! The target is judged on its roles, which it has as well away as here: only
//! after that does whoever asks look where it is, with the answer of
//! `WhyNot::NotInVoice` or of an unknown target.

use disvoice_protocol::{ChannelId, Protection, RoleId, RoleKind, ServerRight, UserId};

use super::{
    Acquaintance, Denied, Met, Powers, RightsTable, Roles, Why, WhyNot, acquaintance,
    can_see_channel,
};

/// What is done against someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gesture {
    /// Delete a message of theirs that one reads (F34).
    DeleteMessage,
    /// Remove the link preview of a message of theirs (F395).
    RemovePreview,
    /// Mute their microphone, or give it back (F108).
    Mute,
    /// Move them to another voice channel (F110).
    Move,
    /// Make them leave the voice (F111).
    RemoveFromVoice,
    /// Stop their share or their webcam (F124, F477).
    StopVideo,
    /// Change their nickname (F283).
    Rename,
    /// Remove their tagline or a link (F296).
    ClearProfile,
    /// Remove their picture (F302).
    RemoveAvatar,
    /// Disconnect them (F40).
    Kick,
    /// Refuse them on the server (F41).
    Ban,
    /// Give them this role (F594).
    GiveRole(RoleId),
    /// Take this role back from them (F594).
    TakeRole(RoleId),
}

/// What a gesture is to whoever does it to themselves.
enum OnOneself {
    /// It needs no right: it is one's own.
    Free,
    /// It needs the right, like on another.
    LikeAnother,
    /// Refused.
    Refused(WhyNot),
}

impl Gesture {
    /// Right that allows it.
    fn right(self) -> ServerRight {
        match self {
            Self::DeleteMessage | Self::RemovePreview => ServerRight::ModerateMessages,
            Self::Mute | Self::Move | Self::RemoveFromVoice | Self::StopVideo => {
                ServerRight::ModerateVoice
            }
            Self::Rename | Self::ClearProfile | Self::RemoveAvatar | Self::Kick | Self::Ban => {
                ServerRight::ManageMembers
            }
            Self::GiveRole(_) | Self::TakeRole(_) => ServerRight::GiveRoles,
        }
    }

    /// Role that it gives or takes back.
    fn role(self) -> Option<RoleId> {
        match self {
            Self::GiveRole(role) | Self::TakeRole(role) => Some(role),
            Self::DeleteMessage
            | Self::RemovePreview
            | Self::Mute
            | Self::Move
            | Self::RemoveFromVoice
            | Self::StopVideo
            | Self::Rename
            | Self::ClearProfile
            | Self::RemoveAvatar
            | Self::Kick
            | Self::Ban => None,
        }
    }

    fn on_oneself(self, by: Powers) -> OnOneself {
        match self {
            Self::DeleteMessage
            | Self::RemovePreview
            | Self::StopVideo
            | Self::Rename
            | Self::RemoveAvatar => OnOneself::Free,
            Self::ClearProfile => OnOneself::LikeAnother,
            Self::Mute | Self::Move | Self::RemoveFromVoice => OnOneself::Refused(WhyNot::Oneself),
            Self::Kick | Self::Ban => OnOneself::Refused(WhyNot::LosingOneself),
            // An admin changes their own roles; the last one stays (F594).
            Self::GiveRole(_) | Self::TakeRole(_) if by.is_admin() => OnOneself::LikeAnother,
            Self::GiveRole(_) | Self::TakeRole(_) => OnOneself::Refused(WhyNot::Oneself),
        }
    }

    /// What protects its target from whoever is not an admin, besides being an
    /// admin.
    fn stopped_by(self) -> Option<(ServerRight, Protection)> {
        match self {
            Self::Rename | Self::ClearProfile | Self::RemoveAvatar | Self::Kick | Self::Ban => {
                Some((ServerRight::ManageMembers, Protection::ManageMembers))
            }
            Self::TakeRole(_) => Some((ServerRight::GiveRoles, Protection::GiveRoles)),
            Self::DeleteMessage
            | Self::RemovePreview
            | Self::Mute
            | Self::Move
            | Self::RemoveFromVoice
            | Self::StopVideo
            | Self::GiveRole(_) => None,
        }
    }

    /// Does one reach someone one knows so well? The author of a message by the
    /// message that one reads, anyone else if one sees them (X204).
    fn reaches(self, known: Acquaintance) -> bool {
        match self {
            Self::DeleteMessage | Self::RemovePreview => known.is_named(),
            Self::Mute
            | Self::Move
            | Self::RemoveFromVoice
            | Self::StopVideo
            | Self::Rename
            | Self::ClearProfile
            | Self::RemoveAvatar
            | Self::Kick
            | Self::Ban
            | Self::GiveRole(_)
            | Self::TakeRole(_) => known.is_seen(),
        }
    }

    /// Answer about someone unknown, or whom one does not see: that of someone
    /// away.
    fn unknown_target(self, by: Powers) -> WhyNot {
        match self {
            Self::Move | Self::RemoveFromVoice => WhyNot::NotInVoice,
            Self::Mute if !by.is_admin() => WhyNot::NotInVoice,
            Self::DeleteMessage
            | Self::RemovePreview
            | Self::Mute
            | Self::StopVideo
            | Self::Rename
            | Self::ClearProfile
            | Self::RemoveAvatar
            | Self::Kick
            | Self::Ban
            | Self::GiveRole(_)
            | Self::TakeRole(_) => WhyNot::UnknownTarget,
        }
    }
}

impl Roles {
    /// May `by` do this to `target`, met so? Where the target is, connected, in
    /// voice or invisible, is looked at after it, and never before. Someone that
    /// `by` does not see answers like someone unknown (F602, X204).
    pub(crate) fn act_on(
        &self,
        by: UserId,
        (target, met): (UserId, Met),
        gesture: Gesture,
    ) -> Result<Why, Denied> {
        let refused = |why| Denied::gesture(gesture, why);
        let powers = self.powers_of(by);
        let powers = powers.ok_or(refused(WhyNot::UnknownIdentity))?;
        let own = (by == target).then(|| gesture.on_oneself(powers));
        if let Some(OnOneself::Free) = own {
            return Ok(Why::Own);
        }
        let why = powers.server(gesture.right()).or_refuse(refused)?;
        if let Some(role) = gesture.role() {
            self.may_hand(by, role, gesture)?;
        }
        if let Some(OnOneself::Refused(why)) = own {
            return Err(refused(why));
        }
        let rank = self.powers_of(target);
        let rank = rank.filter(|rank| {
            let known = acquaintance((by, powers), (target, *rank), met);
            gesture.reaches(known)
        });
        let rank = rank.ok_or(refused(gesture.unknown_target(powers)))?;
        if powers.is_admin() {
            return Ok(why);
        }
        if rank.is_admin() {
            return Err(refused(WhyNot::Protected(Protection::Admin)));
        }
        match gesture.stopped_by() {
            Some((right, protection)) if rank.has(right) => {
                Err(refused(WhyNot::Protected(protection)))
            }
            Some(_) | None => Ok(why),
        }
    }

    /// May `by` give or take back this role, by this gesture, whoever has it
    /// (F594)? Judged on the rights the role gives at this instant, its
    /// parents' included.
    pub(super) fn may_hand(&self, by: UserId, id: RoleId, gesture: Gesture) -> Result<Why, Denied> {
        let refused = |why| Denied::gesture(gesture, why);
        let powers = self.powers_of(by);
        let powers = powers.ok_or(refused(WhyNot::UnknownIdentity))?;
        let why = powers.server(ServerRight::GiveRoles).or_refuse(refused)?;
        let role = self.role(id).ok_or(refused(WhyNot::UnknownRole))?;
        match role.kind {
            RoleKind::Visitor | RoleKind::Everyone => return Err(refused(WhyNot::NeverGiven)),
            RoleKind::Admin if !powers.is_admin() => return Err(refused(WhyNot::AdminsOnly)),
            RoleKind::Admin | RoleKind::Custom => {}
        }
        let stronger = ServerRight::ALL
            .into_iter()
            .find(|right| self.gives(id, *right) && !powers.has(*right));
        match stronger {
            Some(right) => Err(refused(WhyNot::Stronger(right))),
            None => Ok(why),
        }
    }
}

/// Someone, and the voice channel where they are, if any.
pub(crate) type Seated = (UserId, Option<ChannelId>);

impl RightsTable {
    /// May `by` do this to `target` in voice (F600)? Whoever is not an admin
    /// only acts in the channels they see, which that where they are a guest is
    /// not: elsewhere, the target answers as if it were in no voice channel.
    pub(crate) fn act_in_voice(
        &self,
        by: Seated,
        (target, seat): Seated,
        gesture: Gesture,
    ) -> Result<Why, Denied> {
        let met = self.met_in_voice(by, seat);
        let why = self.roles().act_on(by.0, (target, met), gesture)?;
        let everywhere = by.0 == target || self.powers_of(by.0).is_some_and(Powers::is_admin);
        if everywhere || seat.is_some_and(|channel| self.sees_channel(by.0, channel)) {
            Ok(why)
        } else {
            Err(Denied::gesture(gesture, WhyNot::NotInVoice))
        }
    }

    /// How `by` meets whoever has this seat.
    pub(crate) fn met_in_voice(&self, by: Seated, seat: Option<ChannelId>) -> Met {
        Met::in_voice(seat.is_some_and(|channel| self.sees_voice(by, channel)))
    }

    /// Does this person see the voice of this channel? Where they are, always,
    /// a guest included (F110).
    pub(crate) fn sees_voice(&self, (user, seat): Seated, id: ChannelId) -> bool {
        let known = self.channel(id).is_some() && self.powers_of(user).is_some();
        known && (seat == Some(id) || self.sees_channel(user, id))
    }

    /// Does this person see this channel, wherever they are?
    pub(super) fn sees_channel(&self, user: UserId, id: ChannelId) -> bool {
        let known = self.channel(id).zip(self.powers_of(user));
        known.is_some_and(|(channel, powers)| can_see_channel(powers, &channel.policy))
    }
}

#[cfg(test)]
mod tests;
