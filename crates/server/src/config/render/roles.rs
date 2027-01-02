//! `[[roles]]` block (F618): every key that the role has, and no other.

use disvoice_protocol::{RoleColor, RoleKind, RoleName};
use toml_edit::{Array, Item, Table, Value};

use super::super::document::{RoleEntry, RoleSettings, has_own_rights};
use super::super::vocabulary as word;
use super::blocks::{Style, header_decor, same_value, set_field};
use super::{comments, integer};
use crate::rights::OwnRights;

/// Block of a role.
pub(crate) fn role_table(role: &RoleEntry, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::ROLE, style);
    if let Some(id) = role.id {
        set_field(&mut table, word::ID, integer(id.get()), comments::ID, style);
    }
    match role.kind {
        RoleKind::Admin | RoleKind::Visitor | RoleKind::Everyone => {
            let kind = Value::from(word::role_kind_word(role.kind));
            set_field(&mut table, word::KIND, kind, comments::ROLE_KIND, style);
        }
        RoleKind::Custom => {}
    }
    apply_role(&mut table, role, style);
    table
}

/// Writes everything that a role has, but its identifier and its kind.
pub(crate) fn apply_role(table: &mut Table, role: &RoleEntry, style: Style) {
    name_role(table, &role.name, style);
    write_color(table, role.settings.color, style);
    if let Some(parent) = &role.settings.parent {
        write_parent(table, parent, style);
    }
    if has_own_rights(role.kind) {
        write_rights(table, role.settings.rights, style);
    }
}

/// Writes the name of a role.
pub(crate) fn name_role(table: &mut Table, name: &RoleName, style: Style) {
    let name = Value::from(name.as_str());
    set_field(table, word::NAME, name, comments::ROLE_NAME, style);
}

/// Writes what changed of a role, and no other.
pub(crate) fn change_role(
    table: &mut Table,
    (from, to): (&RoleSettings, &RoleSettings),
    style: Style,
) {
    if from.color != to.color {
        write_color(table, to.color, style);
    }
    if let Some(parent) = to
        .parent
        .as_ref()
        .filter(|to| from.parent.as_ref() != Some(to))
    {
        write_parent(table, parent, style);
    }
    if from.rights != to.rights {
        write_rights(table, to.rights, style);
    }
}

fn write_color(table: &mut Table, color: RoleColor, style: Style) {
    let color = Value::from(word::role_color_word(color));
    set_field(table, word::COLOR, color, comments::ROLE_COLOR, style);
}

fn write_parent(table: &mut Table, parent: &RoleName, style: Style) {
    let parent = Value::from(parent.as_str());
    set_field(table, word::PARENT, parent, comments::ROLE_PARENT, style);
}

fn write_rights(table: &mut Table, rights: OwnRights, style: Style) {
    let words: Array = rights.iter().map(word::server_right_word).collect();
    // Their order says nothing: the admin keeps theirs (F632).
    let written = table.get(word::RIGHTS).and_then(Item::as_array);
    let said = |old: &Array| {
        let has = |new: &Value| old.iter().any(|old| same_value(old, new));
        old.len() == words.len() && words.iter().all(has)
    };
    if written.is_some_and(said) {
        return;
    }
    let rights = Value::Array(words);
    set_field(table, word::RIGHTS, rights, comments::ROLE_RIGHTS, style);
}
