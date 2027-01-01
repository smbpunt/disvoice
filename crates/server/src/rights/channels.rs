//! What applies to each channel, wherever it is set (F604, F611): computed
//! once from the stored settings and the roles, then read by everyone. The
//! lists become sets of roles, descendants included, so that deciding is an
//! `AND` between two numbers, with its reason.

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryId, ChannelAction, ChannelFormatting, ChannelId, ChannelType, ErrorCode,
    HistoryMode, Retention,
};

use super::roles::RoleSet;
use super::{Action, HistoryFloor, Roles};
use crate::channel_settings::{Inherited, Level, OwnSettings, PerAction, resolve};
use crate::server_info::{Layout, StoredChannel};

/// Who may do something in a channel: the roles of the list that applies, with
/// their descendants and the admins, and where that list is set. Only means
/// something with the [`Roles`] it was computed from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(super) roles: RoleSet,
    pub(super) level: Level,
}

/// Do the GIFs sent in a channel feed the library (F249)?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Library {
    /// They do: all those who see the channels of the server see this one.
    Fed,
    /// They do not.
    #[default]
    Apart,
}

/// Where a place of chat lives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Place {
    /// Channel of the layout: the roles and the history of the channel decide.
    #[default]
    Layout,
    /// Conversation, as a participant whose floor is this one reaches it
    /// (F320, F330): nothing at or under the floor is readable, and the
    /// roles give nothing (`direct`).
    Conversation(HistoryFloor),
}

/// What decides who sees a place of chat, and who does what there. That of a
/// channel where nothing was computed allows nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChannelPolicy {
    /// Who does each action.
    pub(super) allowed: PerAction<Listed>,
    /// Full history or since arrival.
    pub(crate) history: HistoryMode,
    /// Channel of the layout, or conversation as one of its participants
    /// reaches it.
    pub(crate) place: Place,
    /// Do its GIFs feed the library?
    pub(super) library: Library,
    /// Floor there of the person whose policy this is, in a channel of the
    /// layout ([`Self::reached`]). Without it, nothing of it is readable.
    pub(super) access: Option<HistoryFloor>,
}

impl ChannelPolicy {
    /// Doing this there, to be authorized.
    pub(crate) fn action(&self, action: ChannelAction) -> Action {
        Action::In(action, *self.allowed.get(action))
    }

    /// The same channel as someone reaches it, `access` being their floor there
    /// (F608); `None` if they do not see it.
    pub(crate) fn reached(self, access: Option<HistoryFloor>) -> Self {
        Self { access, ..self }
    }
}

/// What applies to a channel of the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelRules {
    /// Voice or text.
    pub(crate) channel_type: ChannelType,
    /// Who sees it and does what there.
    pub(crate) policy: ChannelPolicy,
    /// Roles that each list names, without their descendants nor the admins:
    /// what « See as » says is missing (F610). They decide nothing.
    pub(super) named: PerAction<RoleSet>,
    /// Formatting of its chat.
    pub(crate) formatting: ChannelFormatting,
    /// How long its files are kept.
    pub(crate) keep_files: Retention,
    /// How long its messages are kept.
    pub(crate) keep_messages: Retention,
    /// Bitrate of its voice; without use in a text channel.
    pub(crate) bitrate: Bitrate,
}

/// The categories and the channels, and what applies to each of them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Channels {
    layout: Layout,
    rules: HashMap<ChannelId, ChannelRules>,
    /// Who sees the channels of a category that have no list of their own.
    categories: HashMap<CategoryId, Listed>,
}

impl Channels {
    /// What `layout` gives with these roles.
    pub(crate) fn new(layout: Layout, roles: &Roles) -> Self {
        let own: HashMap<CategoryId, &OwnSettings> = layout
            .categories
            .iter()
            .map(|category| (category.id, &category.own))
            .collect();
        let view = |category: Option<&OwnSettings>| {
            let lists = category.map(|own| own.allowed.get(ChannelAction::View));
            let server = layout.defaults.allowed.get(ChannelAction::View);
            let (list, level) = resolve(server, lists, None);
            Listed {
                roles: roles.covered(list),
                level,
            }
        };
        let server = view(None);
        let categories = own.iter().map(|(id, own)| (*id, view(Some(own))));
        let rules = layout.channels.iter().map(|channel| {
            let category = channel.category_id.and_then(|id| own.get(&id)).copied();
            let rules = rules_of(&layout, category, channel, (roles, server));
            (channel.id, rules)
        });
        Self {
            categories: categories.collect(),
            rules: rules.collect(),
            layout,
        }
    }

    /// The categories and the channels, as they are stored.
    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// What applies to this channel; `None` if there is none.
    pub(crate) fn rules(&self, id: ChannelId) -> Option<&ChannelRules> {
        self.rules.get(&id)
    }

    /// What applies to this voice channel: `not_found` if it does not exist,
    /// `invalid_state` if it is text.
    pub(crate) fn voice_channel(&self, id: ChannelId) -> Result<&ChannelRules, ErrorCode> {
        let rules = self.rules(id).ok_or(ErrorCode::NotFound)?;
        match rules.channel_type {
            ChannelType::Voice => Ok(rules),
            ChannelType::Text => Err(ErrorCode::InvalidState),
        }
    }

    /// Who sees this channel and does what there.
    pub(crate) fn policy(&self, id: ChannelId) -> Option<ChannelPolicy> {
        self.rules(id).map(|rules| rules.policy)
    }

    /// Each channel, in the order of the server, with what applies to it.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&StoredChannel, &ChannelRules)> {
        let channels = self.layout.channels.iter();
        channels.filter_map(|channel| Some((channel, self.rules(channel.id)?)))
    }

    /// Seeing what is in this category, for what has no list of its own.
    pub(super) fn view_in(&self, category: CategoryId) -> Option<Action> {
        let list = self.categories.get(&category)?;
        Some(Action::In(ChannelAction::View, *list))
    }

    /// Channels of both that someone now sees without having seen them, with
    /// the same roles: some role, held or not, was not allowed in `before`
    /// (F599, X212).
    pub(crate) fn opened_since<'a>(
        &'a self,
        before: &'a Self,
    ) -> impl Iterator<Item = &'a StoredChannel> + 'a {
        let view = |policy: ChannelPolicy| policy.allowed.get(ChannelAction::View).roles;
        self.layout.channels.iter().filter(move |channel| {
            let (now, then) = (self.policy(channel.id), before.policy(channel.id));
            now.zip(then)
                .is_some_and(|(now, then)| !view(then).contains(view(now)))
        })
    }
}

/// What applies to `channel`, in this category if it has one; `server` is who
/// sees the channels of the server.
fn rules_of(
    layout: &Layout,
    category: Option<&OwnSettings>,
    channel: &StoredChannel,
    (roles, server): (&Roles, Listed),
) -> ChannelRules {
    let defaults = &layout.defaults;
    let own = &channel.own;
    let lists = PerAction::new(|action| {
        resolve(
            defaults.allowed.get(action),
            category.map(|own| own.allowed.get(action)),
            Some(own.allowed.get(action)),
        )
    });
    let allowed = PerAction::new(|action| {
        let (list, level) = *lists.get(action);
        Listed {
            roles: roles.covered(list),
            level,
        }
    });
    let own = (category, own);
    ChannelRules {
        channel_type: channel.channel_type,
        named: PerAction::new(|action| roles.named(lists.get(action).0)),
        policy: ChannelPolicy {
            allowed,
            history: applied(defaults.history, own, |own| &own.history),
            place: Place::Layout,
            library: library(roles, allowed.get(ChannelAction::View).roles, server.roles),
            access: None,
        },
        formatting: applied(defaults.formatting, own, |own| &own.formatting),
        keep_files: applied(defaults.keep_files, own, |own| &own.keep_files),
        keep_messages: applied(defaults.keep_messages, own, |own| &own.keep_messages),
        bitrate: applied(defaults.bitrate, own, |own| &own.bitrate),
    }
}

/// Value of a setting for a channel, `server` being that of the server.
fn applied<T: Copy>(
    server: T,
    (category, channel): (Option<&OwnSettings>, &OwnSettings),
    read: fn(&OwnSettings) -> &Inherited<T>,
) -> T {
    *resolve(&server, category.map(read), Some(read(channel))).0
}

/// X205: the library is fed by a channel open to everyone, or to all those who
/// see the channels of the server; if that is only the admins, the first alone.
fn library(roles: &Roles, view: RoleSet, server: RoleSet) -> Library {
    let members = server != roles.covered(&Default::default());
    if roles.has_everybody(view) || (members && view.contains(server)) {
        Library::Fed
    } else {
        Library::Apart
    }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
