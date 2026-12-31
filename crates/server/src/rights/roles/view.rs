//! What the clients are told of the roles: the list and one's own rights, what
//! each member has, and the members whose roles changed.

use disvoice_protocol::{
    Access, HeldRoles, MemberStanding, Protection, Protections, RoleId, RoleIds, RoleInfo,
    RoleList, RoleSettings, RoleSettingsList, RolesView, ServerRight, ServerRights, Standing,
    UserId, ValidationError,
};

use super::Roles;
use crate::rights::Gesture;

impl Roles {
    /// Roles of this identity as everyone reads them, the highest first, and
    /// what protects it; `None` if it is unknown. The same whether it is
    /// connected, away or invisible.
    pub(crate) fn standing_of(&self, user: UserId) -> Option<Standing> {
        let held = self.holders.get(&user)?.without(self.everyone);
        let ids = held
            .ranks()
            .filter_map(|rank| Some(self.list.get(rank)?.id));
        let powers = self.powers_of(user)?;
        let protections = [
            (Protection::Admin, powers.is_admin()),
            (
                Protection::ManageMembers,
                powers.has(ServerRight::ManageMembers),
            ),
            (Protection::GiveRoles, powers.has(ServerRight::GiveRoles)),
        ];
        let protections = protections.into_iter().filter(|(_, held)| *held);
        // Neither fails while the built-in roles are there: each role comes
        // once, and a visitor has theirs.
        Some(Standing {
            roles: HeldRoles::new(ids.collect()).ok()?,
            protections: Protections::new(protections.map(|(kind, _)| kind).collect()).ok()?,
        })
    }

    /// The highest role of this identity, which its messages carry.
    pub(crate) fn highest_of(&self, user: UserId) -> Option<RoleId> {
        let held = self.holders.get(&user)?.without(self.everyone);
        Some(self.list.get(held.ranks().next()?)?.id)
    }

    /// The roles as `user` reads them: their own rights, and what is for the
    /// admins alone if they are one. An unknown identity has no right.
    pub(crate) fn view_for(&self, user: UserId) -> Result<RolesView, ValidationError> {
        let infos = self.list.iter().map(|role| RoleInfo {
            id: role.id,
            name: role.name.clone(),
            color: role.color,
            kind: role.kind,
        });
        Ok(RolesView {
            list: RoleList::new(infos.collect())?,
            access: self.access_of(user)?,
        })
    }

    fn access_of(&self, user: UserId) -> Result<Access, ValidationError> {
        let powers = self.powers_of(user);
        if powers.is_some_and(|powers| powers.is_admin()) {
            let settings = self.list.iter().map(|role| {
                Ok(RoleSettings {
                    role_id: role.id,
                    parent_id: role.parent,
                    rights: ServerRights::new(role.rights.iter().collect())?,
                })
            });
            let settings = settings.collect::<Result<_, ValidationError>>()?;
            return Ok(Access::Admin {
                settings: RoleSettingsList::new(settings)?,
            });
        }
        let has = |right: &ServerRight| powers.is_some_and(|powers| powers.has(*right));
        let rights = ServerRight::ALL.into_iter().filter(has);
        let ids = self.list.iter().map(|role| role.id);
        let may_give = ids.filter(|id| self.may_hand(user, *id, Gesture::GiveRole(*id)).is_ok());
        Ok(Access::Member {
            rights: ServerRights::new(rights.collect())?,
            may_give: RoleIds::new(may_give.collect())?,
        })
    }

    /// Members whose standing is not what it was in `before`, by identifier.
    /// Newcomers are not among them: nobody knew them.
    pub(crate) fn changed_since(&self, before: &Self) -> Vec<MemberStanding> {
        let same_list = self.list == before.list;
        let moved = self.holders.iter().filter(|(user, held)| {
            let held_before = before.holders.get(*user);
            held_before.is_some_and(|before| !same_list || before != *held)
        });
        let changed = moved.filter_map(|(user, _)| {
            let standing = self.standing_of(*user)?;
            (before.standing_of(*user).as_ref() != Some(&standing)).then_some(MemberStanding {
                user_id: *user,
                standing,
            })
        });
        let mut changed: Vec<MemberStanding> = changed.collect();
        changed.sort_by_key(|member| member.user_id);
        changed
    }
}
