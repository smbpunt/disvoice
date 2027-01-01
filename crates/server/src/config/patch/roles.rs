//! Patching of the roles (F618): their blocks, and every line that quotes one
//! by its name.

use disvoice_protocol::{Position, RoleId, RoleKind, RoleName, RoleNameKey, SettingKey};
use toml_edit::{Array, ArrayOfTables, Item, Table, Value};

use super::super::diff::{Change, RoleChange};
use super::super::document::{Renames, RoleEntry, RoleSettings};
use super::super::render::{Style, apply_role, change_role, name_role, prepend_id, role_table};
use super::super::vocabulary as word;
use super::layout::{channel_lists, take};
use super::{PatchError, table_id, tables_or_new};

/// Changes of the roles, sorted by kind.
#[derive(Default)]
pub(super) struct RoleChanges<'a> {
    creates: Vec<(&'a RoleEntry, Position)>,
    renames: Vec<(RoleId, &'a RoleName)>,
    updates: Vec<(RoleId, (&'a RoleSettings, &'a RoleSettings))>,
    moves: Vec<(RoleId, Position)>,
    deletes: Vec<RoleId>,
}

impl<'a> RoleChanges<'a> {
    /// Those among `changes`.
    pub(super) fn of(changes: &'a [Change]) -> Self {
        let mut sorted = Self::default();
        for change in changes {
            if let Change::Role(change) = change {
                sorted.add(change);
            }
        }
        sorted
    }

    fn add(&mut self, change: &'a RoleChange) {
        match change {
            RoleChange::Create { role, position } => self.creates.push((role, *position)),
            RoleChange::Rename { id, to, .. } => self.renames.push((*id, to)),
            RoleChange::Update { id, from, to, .. } => self.updates.push((*id, (from, to))),
            RoleChange::Move { id, position, .. } => self.moves.push((*id, *position)),
            RoleChange::Delete { id, .. } => self.deletes.push(*id),
        }
    }

    fn is_empty(&self) -> bool {
        self.creates.is_empty()
            && self.renames.is_empty()
            && self.updates.is_empty()
            && self.moves.is_empty()
            && self.deletes.is_empty()
    }

    /// Applies them to the file. The blocks that move are taken out, then put
    /// back in order, as those of the channels.
    pub(super) fn apply(self, root: &mut Table) -> Result<(), PatchError> {
        if self.is_empty() {
            return Ok(());
        }
        let roles = tables_or_new(root, word::ROLES)?;
        // First: another role may take the name of one that goes.
        let gone = self.deletes.iter().filter_map(|id| delete(roles, *id));
        let gone: Vec<RoleNameKey> = gone.collect();
        let mut quoted = Renames::new();
        for (id, name) in &self.renames {
            let role = find(roles, *id)?;
            // Its name in this file, which is not always the one it had in the
            // document that the change comes from.
            if let Some(old) = role.get(word::NAME).and_then(Item::as_str)
                && let Ok(old) = RoleName::new(old)
            {
                quoted.insert(old.key(), (*name).clone());
            }
            name_role(role, name, Style::Commented);
        }
        for role in roles.iter_mut() {
            requote(
                role.get_mut(word::PARENT).and_then(Item::as_value_mut),
                &quoted,
            );
        }
        for (id, change) in &self.updates {
            change_role(find(roles, *id)?, *change, Style::Commented);
        }
        let mut placed = Vec::new();
        for (id, position) in &self.moves {
            let role = take(roles, id.get()).ok_or(PatchError::MissingRole(*id))?;
            placed.push((*position, role));
        }
        for (role, position) in &self.creates {
            placed.push((*position, created(roles, role)));
        }
        place(roles, placed);
        if !quoted.is_empty() || !gone.is_empty() {
            for_each_list(root, |list| {
                list.retain(|quote| !gone.iter().any(|name| is_named(quote, name)));
                list.iter_mut()
                    .for_each(|quote| requote(Some(quote), &quoted));
            });
        }
        Ok(())
    }
}

/// Puts blocks back at their target position, by increasing position. The file
/// may have fewer roles than the document that the change comes from: a created
/// role stays above the built-in ones of the end.
fn place(roles: &mut ArrayOfTables, mut placed: Vec<(Position, Table)>) {
    placed.sort_by_key(|(position, _)| *position);
    for (position, role) in placed {
        let end = match kind_of(&role) {
            Some(_) => None,
            None => roles.iter().position(|role| {
                let kind = kind_of(role);
                matches!(kind, Some(RoleKind::Visitor | RoleKind::Everyone))
            }),
        };
        let index = usize::try_from(position.0).unwrap_or(usize::MAX);
        roles.insert(index.min(end.unwrap_or(roles.len())), role);
    }
}

/// Kind that the block of a built-in role says.
fn kind_of(role: &Table) -> Option<RoleKind> {
    let kind = role.get(word::KIND).and_then(Item::as_str);
    kind.and_then(word::role_kind_from)
}

fn find(roles: &mut ArrayOfTables, id: RoleId) -> Result<&mut Table, PatchError> {
    let mut roles = roles.iter_mut();
    let role = roles.find(|role| table_id(role) == Some(id.get()));
    role.ok_or(PatchError::MissingRole(id))
}

/// Takes the block of this role out, and gives its children to its parent, as
/// whoever deletes it in a client (F596); its name, for the lists that it
/// leaves. What the file says of them is written next.
fn delete(roles: &mut ArrayOfTables, id: RoleId) -> Option<RoleNameKey> {
    let role = take(roles, id.get())?;
    let name = role.get(word::NAME).and_then(Item::as_str);
    let name = RoleName::new(name?).ok()?;
    let parent = role.get(word::PARENT).and_then(Item::as_str);
    if let Some(parent) = parent.and_then(|parent| RoleName::new(parent).ok()) {
        let adopted = Renames::from([(name.key(), parent)]);
        for child in roles.iter_mut() {
            let quote = child.get_mut(word::PARENT).and_then(Item::as_value_mut);
            requote(quote, &adopted);
        }
    }
    Some(name.key())
}

/// Block of a created role: the one without identifier that stands for it, if
/// there is one (the server writes the identifier there), otherwise a new one.
fn created(roles: &mut ArrayOfTables, role: &RoleEntry) -> Table {
    let stands_for = |table: &Table| {
        let text = |key| table.get(key).and_then(Item::as_str);
        let named = || {
            let name = text(word::NAME).and_then(|name| RoleName::new(name).ok());
            name.is_some_and(|name| name.key() == role.name.key())
        };
        let kind = kind_of(table);
        table_id(table).is_none()
            && match role.kind {
                RoleKind::Admin | RoleKind::Visitor | RoleKind::Everyone => kind == Some(role.kind),
                RoleKind::Custom => kind.is_none() && named(),
            }
    };
    let adopted = role
        .id
        .and_then(|id| Some((id, roles.iter().position(stands_for)?)));
    let Some((id, index)) = adopted else {
        return role_table(role, Style::Commented);
    };
    let mut table = roles.remove(index);
    prepend_id(&mut table, id.get());
    apply_role(&mut table, role, Style::Commented);
    table
}

/// Every list of roles of the file: those of `[defaults]`, of the categories and
/// of the channels.
fn for_each_list(root: &mut Table, mut change: impl FnMut(&mut Array)) {
    let mut in_block = |block: &mut Table| {
        for key in SettingKey::all() {
            let list = block.get_mut(word::setting_key(key));
            if let Some(list) = list.and_then(Item::as_array_mut) {
                change(list);
            }
        }
    };
    if let Some(defaults) = root.get_mut(word::DEFAULTS).and_then(Item::as_table_mut) {
        in_block(defaults);
    }
    for blocks in channel_lists(root) {
        blocks.iter_mut().for_each(&mut in_block);
    }
    let categories = root.get_mut(word::CATEGORIES);
    if let Some(categories) = categories.and_then(Item::as_array_of_tables_mut) {
        categories.iter_mut().for_each(in_block);
    }
}

fn is_named(quote: &Value, name: &RoleNameKey) -> bool {
    let quoted = quote.as_str().and_then(|quoted| RoleName::new(quoted).ok());
    quoted.is_some_and(|quoted| quoted.key() == *name)
}

/// Writes the new name of the role that `quote` names, and keeps its comments.
fn requote(quote: Option<&mut Value>, names: &Renames) {
    let Some(quote) = quote else { return };
    let named = quote.as_str().and_then(|name| RoleName::new(name).ok());
    if let Some(new) = named.and_then(|name| names.get(&name.key())) {
        let mut value = Value::from(new.as_str());
        *value.decor_mut() = quote.decor().clone();
        *quote = value;
    }
}
