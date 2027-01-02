//! Which element of the server a block without identifier is (F629). The
//! server writes the identifiers into the configuration file; until it can, the
//! blocks that it created have none there, and must not be created again.
//!
//! A block that had its identifier and lost it is not recognized: removing the
//! line is how an admin asks for a new channel.

use std::collections::BTreeSet;

use disvoice_protocol::{CategoryId, ChannelId, RoleId};

use crate::config::{CategoryEntry, ChannelEntry, ConfigDocument, DocumentParts, RoleEntry};
use crate::provisioning::InvalidConfig;

/// Identifiers of roles, categories and channels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Ids {
    pub(super) roles: BTreeSet<RoleId>,
    pub(super) categories: BTreeSet<CategoryId>,
    pub(super) channels: BTreeSet<ChannelId>,
}

impl Ids {
    /// Those that `document` gives.
    pub(super) fn of(document: &ConfigDocument) -> Self {
        let inside = document.categories().iter().flat_map(|c| &c.channels);
        let channels = document.channels().iter().chain(inside);
        Self {
            roles: document.roles().iter().filter_map(|r| r.id).collect(),
            categories: document.categories().iter().filter_map(|c| c.id).collect(),
            channels: channels.filter_map(|channel| channel.id).collect(),
        }
    }

    /// These, without those of `others`.
    pub(super) fn without(&self, others: &Self) -> Self {
        Self {
            roles: &self.roles - &others.roles,
            categories: &self.categories - &others.categories,
            channels: &self.channels - &others.channels,
        }
    }

    /// These and `others`.
    pub(super) fn with(&self, others: &Self) -> Self {
        Self {
            roles: &self.roles | &others.roles,
            categories: &self.categories | &others.categories,
            channels: &self.channels | &others.channels,
        }
    }

    /// Those that `others` has too.
    pub(super) fn among(&self, others: &Self) -> Self {
        Self {
            roles: &self.roles & &others.roles,
            categories: &self.categories & &others.categories,
            channels: &self.channels & &others.channels,
        }
    }

    /// Is there none?
    pub(super) fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.categories.is_empty() && self.channels.is_empty()
    }
}

/// How much a block must look like an element to be it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Likeness {
    /// Same place, name and settings.
    Twin,
    /// Same place and name; same type for a channel.
    Named,
    /// Same name and type, wherever it is: it was moved.
    Moved,
    /// Same place and name, whatever its type: as the rewriting of the file
    /// recognizes a block (`config::patch`).
    Homonym,
}

/// Where a channel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Home {
    Root,
    Category(CategoryId),
    /// In a category that the server does not have yet.
    New,
}

impl Home {
    fn of(category: &CategoryEntry) -> Self {
        category.id.map_or(Home::New, Home::Category)
    }
}

/// `file`, whose blocks that stand for an element of `synced`, the last
/// synchronized version, have its identifier: those of `unwritten`, which the
/// file never showed. A role is known by its name all the same (F618).
pub(super) fn with_unwritten(
    file: &ConfigDocument,
    synced: &ConfigDocument,
    unwritten: &Ids,
) -> Result<ConfigDocument, InvalidConfig> {
    let file = file.identified(synced.roles());
    let free = unwritten.without(&Ids::of(&file));
    let likeness = [Likeness::Twin, Likeness::Named, Likeness::Moved];
    recognize(&file, synced, free, &likeness)
}

/// `file`, whose new blocks that `state` already has, exactly as they are and
/// though they are not `known`, have their identifier: the server was stopped
/// between the writing of the database and that of the synchronized version.
pub(super) fn with_already_created(
    file: &ConfigDocument,
    known: &Ids,
    state: &ConfigDocument,
) -> Result<ConfigDocument, InvalidConfig> {
    let free = Ids::of(state).without(known);
    let is_new = |role: &&RoleEntry| role.id.is_some_and(|id| free.roles.contains(&id));
    let is_twin = |known: &&RoleEntry| {
        let mut roles = file.roles().iter().filter(|role| role.id.is_none());
        roles.any(|role| role.name == known.name && role.settings == known.settings)
    };
    let roles = state.roles().iter().filter(is_new).filter(is_twin);
    let roles: Vec<RoleEntry> = roles.cloned().collect();
    let file = file.identified(&roles);
    let free = free.without(&Ids::of(&file));
    recognize(&file, state, free, &[Likeness::Twin])
}

/// `file`, just applied, whose created blocks have the identifiers that the
/// database gave them, those of `after` that `before` does not have.
pub(super) fn with_created(
    file: &ConfigDocument,
    before: &Ids,
    after: &ConfigDocument,
) -> Result<ConfigDocument, InvalidConfig> {
    let file = file.identified(after.roles());
    let free = Ids::of(after).without(before).without(&Ids::of(&file));
    recognize(&file, after, free, &[Likeness::Twin, Likeness::Named])
}

/// `file`, whose blocks have the identifiers of the elements of `state` of the
/// same name: nothing is known of the file, and the database is right.
pub(super) fn with_homonyms(
    file: &ConfigDocument,
    state: &ConfigDocument,
) -> Result<ConfigDocument, InvalidConfig> {
    let file = file.identified(state.roles());
    let free = Ids::of(state).without(&Ids::of(&file));
    recognize(&file, state, free, &[Likeness::Homonym])
}

/// `file` and the elements `kept` of `synced`, whose blocks it does not have any
/// more: put back, a block is the same element. Without them if it cannot have
/// them, for lack of a role that they quote.
pub(super) fn with_kept(
    file: &ConfigDocument,
    synced: &ConfigDocument,
    kept: &Ids,
) -> ConfigDocument {
    let is_kept =
        |channel: &&ChannelEntry| channel.id.is_some_and(|id| kept.channels.contains(&id));
    let of = |channels: &[ChannelEntry]| -> Vec<ChannelEntry> {
        channels.iter().filter(is_kept).cloned().collect()
    };
    let mut channels = file.channels().to_vec();
    channels.extend(of(synced.channels()));
    let mut categories = file.categories().to_vec();
    for category in synced.categories() {
        let inside = of(&category.channels);
        let same = categories.iter_mut().find(|other| other.id == category.id);
        match (same, category.id) {
            (Some(same), _) => same.channels.extend(inside),
            (None, Some(id)) if kept.categories.contains(&id) => categories.push(CategoryEntry {
                channels: inside,
                ..category.clone()
            }),
            (None, _) => channels.extend(inside),
        }
    }
    let mut roles = file.roles().to_vec();
    let is_kept = |role: &&RoleEntry| role.id.is_some_and(|id| kept.roles.contains(&id));
    for role in synced.roles().iter().filter(is_kept) {
        // Above the last two, which are built-in.
        roles.insert(roles.len().saturating_sub(2), role.clone());
    }
    with_layout(file, roles, channels, categories).unwrap_or_else(|_| file.clone())
}

/// Gives to the categories and channels of `file` without identifier that of
/// the element of `known` that they are, among those of `free`, each once. The
/// closest likeness first, for the whole file.
fn recognize(
    file: &ConfigDocument,
    known: &ConfigDocument,
    mut free: Ids,
    likeness: &[Likeness],
) -> Result<ConfigDocument, InvalidConfig> {
    if free.is_empty() {
        return Ok(file.clone());
    }
    let mut categories = file.categories().to_vec();
    for likeness in likeness {
        for category in categories.iter_mut().filter(|c| c.id.is_none()) {
            category.id = same_category(category, known, &mut free, *likeness);
        }
    }
    let mut channels = file.channels().to_vec();
    for likeness in likeness {
        let mut give = |home: Home, channels: &mut [ChannelEntry]| {
            for channel in channels.iter_mut().filter(|c| c.id.is_none()) {
                channel.id = same_channel((home, channel), known, &mut free, *likeness);
            }
        };
        give(Home::Root, &mut channels);
        for category in &mut categories {
            give(Home::of(category), &mut category.channels);
        }
    }
    with_layout(file, file.roles().to_vec(), channels, categories)
}

fn same_category(
    category: &CategoryEntry,
    known: &ConfigDocument,
    free: &mut Ids,
    likeness: Likeness,
) -> Option<CategoryId> {
    let is_same = |other: &&CategoryEntry| {
        let same_settings = match likeness {
            Likeness::Twin => other.own == category.own,
            Likeness::Named | Likeness::Moved | Likeness::Homonym => true,
        };
        other.name == category.name && same_settings
    };
    let mut same = known.categories().iter().filter(is_same);
    same.find_map(|other| other.id.filter(|id| free.categories.remove(id)))
}

fn same_channel(
    (home, channel): (Home, &ChannelEntry),
    known: &ConfigDocument,
    free: &mut Ids,
    likeness: Likeness,
) -> Option<ChannelId> {
    let is_same = |(other_home, other): &(Home, &ChannelEntry)| {
        let same_home = *other_home == home && home != Home::New;
        let same_type = other.settings.channel_type == channel.settings.channel_type;
        let alike = match likeness {
            Likeness::Twin => same_home && other.settings == channel.settings,
            Likeness::Named => same_home && same_type,
            Likeness::Moved => same_type,
            Likeness::Homonym => same_home,
        };
        other.name == channel.name && alike
    };
    let root = known.channels().iter().map(|channel| (Home::Root, channel));
    let inside = known.categories().iter().flat_map(|category| {
        let channels = category.channels.iter();
        channels.map(|channel| (Home::of(category), channel))
    });
    let mut same = root.chain(inside).filter(is_same);
    same.find_map(|(_, other)| other.id.filter(|id| free.channels.remove(id)))
}

/// `document` with these roles, channels and categories.
fn with_layout(
    document: &ConfigDocument,
    roles: Vec<RoleEntry>,
    channels: Vec<ChannelEntry>,
    categories: Vec<CategoryEntry>,
) -> Result<ConfigDocument, InvalidConfig> {
    let parts = DocumentParts {
        settings: document.settings().clone(),
        roles,
        defaults: document.defaults().clone(),
        network: document.network().clone(),
        preview_domains: document.preview_domains().clone(),
        admins: document.admins().to_vec(),
        bans: document.bans().to_vec(),
        channels,
        categories,
    };
    ConfigDocument::new(parts).map_err(|error| InvalidConfig {
        line: None,
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests;
