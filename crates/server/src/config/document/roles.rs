//! Roles of the document (F618): each one is quoted by its name, in the lists
//! of the channels and as a parent. What the file says of them is checked as a
//! whole when the document is built: afterwards every quoted name is a role
//! that may be there, written as its block writes it.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{MAX_ROLES, RoleColor, RoleId, RoleKind, RoleName, RoleNameKey};

use super::{CategoryEntry, ChannelEntry, DocumentParts, NamedDefaults, NamedOwn, RoleNames};
use crate::rights::OwnRights;

/// Color, parent and rights of a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleSettings {
    /// Color.
    pub(crate) color: RoleColor,
    /// Role whose rights it has too; none for a built-in one.
    pub(crate) parent: Option<RoleName>,
    /// Rights it gives by itself.
    pub(crate) rights: OwnRights,
}

/// Role of the document, the highest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleEntry {
    /// Stable identifier; `None`: a built-in role is known by its kind, another
    /// by its name, and one that has neither is created.
    pub(crate) id: Option<RoleId>,
    /// Built-in, or created by the admins.
    pub(crate) kind: RoleKind,
    /// Name.
    pub(crate) name: RoleName,
    /// Color, parent and rights.
    pub(crate) settings: RoleSettings,
}

/// Inconsistency of the roles, or of a list that quotes them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RolesError {
    /// Two roles carry the same identifier.
    #[error("l'identifiant de rôle {0} apparaît deux fois")]
    DuplicateId(RoleId),
    /// Two roles have the same name, whatever its case.
    #[error("deux rôles s'appellent « {0} » (majuscules et minuscules ne comptent pas)")]
    DuplicateName(RoleName),
    /// The server cannot do without this one (F593).
    #[error("le rôle d'office kind = \"{}\" manque : il se renomme, mais ne se supprime pas", kind_word(*.0))]
    MissingBuiltIn(RoleKind),
    /// A built-in role is there twice.
    #[error("deux rôles ont kind = \"{}\"", kind_word(*.0))]
    DuplicateBuiltIn(RoleKind),
    /// A built-in role is not in its place (F595).
    #[error(
        "« {0} » n'est pas à sa place : le rôle kind = \"admin\" est le premier bloc [[roles]], \
         kind = \"visitor\" puis kind = \"everyone\" sont les derniers"
    )]
    Misplaced(RoleName),
    /// More roles than a server has.
    #[error("{MAX_ROLES} rôles au plus, rôles d'office compris")]
    TooMany(RoleName),
    /// The parent of a role is not a role.
    #[error("le parent de « {role} », « {parent} », n'est pas un rôle du fichier")]
    UnknownParent { role: RoleName, parent: RoleName },
    /// The admins and the visitors are nobody's parent (F592).
    #[error("« {parent} » ne peut pas être le parent de « {role} », ni d'aucun rôle")]
    NeverParent { role: RoleName, parent: RoleName },
    /// A role descends from itself (F592).
    #[error("le rôle « {0} » descend de lui-même")]
    Cycle(RoleName),
    /// A list quotes a role that does not exist.
    #[error("aucun rôle ne s'appelle « {0} »")]
    Unknown(RoleName),
    /// A list quotes the role of the admins or that of the visitors, which no
    /// list holds (X194).
    #[error(
        "le rôle « {0} » ne se met pas dans une liste : les admins ont toujours le droit, \
         [] veut dire « admins seulement »"
    )]
    NeverListed(RoleName),
}

fn kind_word(kind: RoleKind) -> &'static str {
    super::super::vocabulary::role_kind_word(kind)
}

/// Checks the roles and everything that quotes them, then writes each quote as
/// the role is named: two documents that say the same are equal.
pub(super) fn settle(parts: &mut DocumentParts) -> Result<(), RolesError> {
    let named = check_names(&parts.roles)?;
    check_built_in(&parts.roles)?;
    check_parents(&parts.roles, &named)?;
    for name in quoted(parts) {
        match named.get(&name.key()).map(|role| role.kind) {
            Some(RoleKind::Everyone | RoleKind::Custom) => {}
            Some(RoleKind::Admin | RoleKind::Visitor) => {
                return Err(RolesError::NeverListed(name.clone()));
            }
            None => return Err(RolesError::Unknown(name.clone())),
        }
    }
    let written = named.into_values().map(|role| {
        let name = role.name.clone();
        (name.key(), name)
    });
    let written: Renames = written.collect();
    requote(parts, |name| {
        Some(written.get(&name.key()).unwrap_or(name).clone())
    });
    Ok(())
}

/// The roles by the keys of their names, which are all different, as are their
/// identifiers.
fn check_names(roles: &[RoleEntry]) -> Result<HashMap<RoleNameKey, &RoleEntry>, RolesError> {
    if let Some(extra) = roles.get(MAX_ROLES) {
        return Err(RolesError::TooMany(extra.name.clone()));
    }
    let mut ids = HashSet::new();
    let mut named = HashMap::new();
    for role in roles {
        if let Some(id) = role.id
            && !ids.insert(id)
        {
            return Err(RolesError::DuplicateId(id));
        }
        if named.insert(role.name.key(), role).is_some() {
            return Err(RolesError::DuplicateName(role.name.clone()));
        }
    }
    Ok(named)
}

/// Each built-in role is there once, in its place.
fn check_built_in(roles: &[RoleEntry]) -> Result<(), RolesError> {
    let places = [
        (RoleKind::Admin, 0),
        (RoleKind::Visitor, roles.len().saturating_sub(2)),
        (RoleKind::Everyone, roles.len().saturating_sub(1)),
    ];
    let of = |kind| roles.iter().filter(move |role| role.kind == kind);
    for (kind, _) in places {
        match of(kind).count() {
            0 => return Err(RolesError::MissingBuiltIn(kind)),
            1 => {}
            _ => return Err(RolesError::DuplicateBuiltIn(kind)),
        }
    }
    for (kind, place) in places {
        if let Some(role) = of(kind).next()
            && roles.get(place).map(|there| there.kind) != Some(kind)
        {
            return Err(RolesError::Misplaced(role.name.clone()));
        }
    }
    Ok(())
}

/// Each parent is a role that may be one, and no role descends from itself.
fn check_parents(
    roles: &[RoleEntry],
    named: &HashMap<RoleNameKey, &RoleEntry>,
) -> Result<(), RolesError> {
    let parent_of = |role: &RoleEntry| {
        let parent = role.settings.parent.as_ref()?;
        named.get(&parent.key()).copied()
    };
    for role in roles {
        let Some(parent) = &role.settings.parent else {
            continue;
        };
        let (role_name, parent) = (role.name.clone(), parent.clone());
        match parent_of(role).map(|parent| parent.kind) {
            Some(RoleKind::Everyone | RoleKind::Custom) => {}
            Some(RoleKind::Admin | RoleKind::Visitor) => {
                return Err(RolesError::NeverParent {
                    role: role_name,
                    parent,
                });
            }
            None => {
                return Err(RolesError::UnknownParent {
                    role: role_name,
                    parent,
                });
            }
        }
    }
    for role in roles {
        // Each parent once: more steps than roles, and it goes round.
        let mut current = parent_of(role);
        for _ in roles {
            match current {
                Some(ancestor) if ancestor.name == role.name => {
                    return Err(RolesError::Cycle(role.name.clone()));
                }
                Some(ancestor) => current = parent_of(ancestor),
                None => break,
            }
        }
    }
    Ok(())
}

/// Every role that a list quotes, as often as it does.
fn quoted(parts: &DocumentParts) -> impl Iterator<Item = &RoleName> {
    let channels = super::all_channels(&parts.channels, &parts.categories);
    let owns = parts.categories.iter().map(|category| &category.own);
    let owns = owns.chain(channels.map(|channel| &channel.settings.own));
    let own = owns.flat_map(|own| own.allowed.iter().filter_map(|(_, list)| list.own()));
    let server = parts.defaults.allowed.iter().map(|(_, list)| list);
    server.chain(own).flat_map(RoleNames::as_slice)
}

/// Names by which some roles are quoted from now on.
pub(crate) type Renames = HashMap<RoleNameKey, RoleName>;

/// Writes each quote, in the lists and as a parent, as `named` says; `None`
/// takes it out.
pub(super) fn requote(
    parts: &mut DocumentParts,
    named: impl Fn(&RoleName) -> Option<RoleName> + Copy,
) {
    for role in &mut parts.roles {
        let parent = role.settings.parent.take();
        role.settings.parent = parent.and_then(|parent| named(&parent));
    }
    let list = |list: &RoleNames| {
        let names = list.as_slice().iter().filter_map(named);
        Ok::<_, std::convert::Infallible>(RoleNames::new(names))
    };
    let own = |own: &mut NamedOwn| {
        let Ok(quoted) = own.with_lists(list);
        *own = quoted;
    };
    let channels = |channels: &mut Vec<ChannelEntry>| {
        for channel in channels {
            own(&mut channel.settings.own);
        }
    };
    let Ok(defaults): Result<NamedDefaults, _> = parts.defaults.with_lists(list);
    parts.defaults = defaults;
    channels(&mut parts.channels);
    for category in &mut parts.categories {
        let CategoryEntry {
            own: settings,
            channels: inside,
            ..
        } = category;
        own(settings);
        channels(inside);
    }
}

/// For each role of `after`, the one of `before` that it is, by its rank: the
/// one of its identifier; without one, the built-in of its kind, or the one of
/// its name that no other block claims by its identifier. `None`: it is created.
pub(crate) fn recognized(before: &[RoleEntry], after: &[RoleEntry]) -> Vec<Option<usize>> {
    let claimed: HashSet<RoleId> = after.iter().filter_map(|role| role.id).collect();
    let is_same = |old: &RoleEntry, role: &RoleEntry| match (role.id, role.kind) {
        (Some(id), _) => old.id == Some(id),
        (None, RoleKind::Custom) => {
            old.name.key() == role.name.key() && old.id.is_some_and(|id| !claimed.contains(&id))
        }
        (None, kind) => old.kind == kind,
    };
    let of = |role: &RoleEntry| before.iter().position(|old| is_same(old, role));
    after.iter().map(of).collect()
}

/// Does a role of this kind have rights of its own to set (F593)?
pub(crate) fn has_own_rights(kind: RoleKind) -> bool {
    match kind {
        RoleKind::Everyone | RoleKind::Custom => true,
        RoleKind::Admin | RoleKind::Visitor => false,
    }
}
