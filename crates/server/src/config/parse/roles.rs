//! `[[roles]]` blocks (F618): one role each, the highest first. Every key that
//! a role has is required: none of its rights is taken or given by guess.

use disvoice_protocol::{RoleColor, RoleKind, RoleName, ServerRight};
use toml_edit::Item;

use super::super::document::{RoleEntry, RoleSettings, has_own_rights};
use super::super::vocabulary as word;
use super::ParseError;
use super::fields::{Fields, FromItem, convert, word_of};
use crate::rights::OwnRights;

/// The roles of the file.
pub(super) fn roles(root: &Fields) -> Result<Vec<RoleEntry>, ParseError> {
    root.tables(word::ROLES, word::ROLE_KEYS, role)
}

fn role(fields: &Fields) -> Result<RoleEntry, ParseError> {
    let kind = fields.optional(word::KIND, built_in)?;
    let kind = kind.unwrap_or(RoleKind::Custom);
    Ok(RoleEntry {
        id: fields.optional(word::ID, convert)?,
        kind,
        name: fields.required(word::NAME, convert)?,
        settings: RoleSettings {
            color: fields.required(word::COLOR, convert)?,
            parent: parent(fields, kind)?,
            rights: rights(fields, kind)?,
        },
    })
}

/// A created role has no `kind`.
fn built_in(item: &Item) -> Result<RoleKind, String> {
    let built_in = |text: &str| {
        word::role_kind_from(text).filter(|kind| match kind {
            RoleKind::Admin | RoleKind::Visitor | RoleKind::Everyone => true,
            RoleKind::Custom => false,
        })
    };
    let kind = item.as_str().and_then(built_in);
    kind.ok_or_else(|| {
        "\"admin\", \"visitor\" ou \"everyone\" attendu ; un rôle créé n'a pas cette ligne"
            .to_owned()
    })
}

/// The role whose rights it has too: chosen for a created role, and only for it
/// (F593).
fn parent(fields: &Fields, kind: RoleKind) -> Result<Option<RoleName>, ParseError> {
    match kind {
        RoleKind::Custom => fields.required(word::PARENT, convert).map(Some),
        RoleKind::Admin | RoleKind::Visitor | RoleKind::Everyone => {
            match fields.optional(word::PARENT, convert::<RoleName>)? {
                Some(_) => Err(fields.invalid(word::PARENT, "un rôle d'office n'a pas de parent")),
                None => Ok(None),
            }
        }
    }
}

/// The rights it gives by itself; neither the admins, who have them all, nor the
/// visitors have some to set.
fn rights(fields: &Fields, kind: RoleKind) -> Result<OwnRights, ParseError> {
    if has_own_rights(kind) {
        return fields.required(word::RIGHTS, convert);
    }
    match fields.optional(word::RIGHTS, convert::<OwnRights>)? {
        Some(_) => Err(fields.invalid(
            word::RIGHTS,
            "les admins ont tous les droits et les visiteurs aucun : retirer la ligne",
        )),
        None => Ok(OwnRights::default()),
    }
}

impl FromItem for RoleColor {
    fn from_item(item: &Item) -> Result<Self, String> {
        let words = Self::ALL.map(word::role_color_word).join(", ");
        word_of(
            item,
            word::role_color_from,
            &format!("une couleur parmi {words}"),
        )
    }
}

impl FromItem for OwnRights {
    fn from_item(item: &Item) -> Result<Self, String> {
        let expected = || {
            let words = ServerRight::ALL.map(word::server_right_word).join(", ");
            format!("liste de droits attendue, parmi {words} ; [] pour aucun")
        };
        let rights = item.as_array().ok_or_else(expected)?.iter().map(|value| {
            let right = value.as_str().and_then(word::server_right_from);
            right.ok_or_else(expected)
        });
        let rights = rights.collect::<Result<Vec<_>, String>>()?;
        Ok(Self::of(&rights))
    }
}
