//! The question asked over the administration page (F596, F609, F614): what
//! the server says that the change would do, in the names known here. One
//! window for every change that asks.

use disvoice_protocol::{
    ChannelId, CleanupCount, Impact, ImpactKind, KeepChange, KeepChanges, Kept, RoleId, ViewChange,
    ViewChanges,
};

use super::super::super::intent::Intent;
use super::super::super::panels::admin::AdminPanel;
use crate::i18n::{AdminAction, AgreementLabel, AgreementText, CommonLabel, Lang, Shown};
use crate::state::ServerState;

/// A question asked over the page before a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminQuestionView {
    /// Title.
    pub title: String,
    /// What is said first, one paragraph each.
    pub lines: Vec<String>,
    /// The channels it changes, by what happens to them.
    pub channels: Vec<ChangedChannelsView>,
    /// Name of the button that says yes.
    pub agree: String,
    /// What it sends; `None` while the server is away.
    pub confirm: Option<Intent>,
}

/// Channels to which the same happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedChannelsView {
    /// What happens to them, unless the title says it.
    pub heading: Option<String>,
    /// Each of them, in the order of the server.
    pub rows: Vec<ChangedChannelView>,
    /// « et 12 autres canaux ».
    pub more: Option<String>,
    /// What would be deleted at once, for all of them.
    pub leaving: Option<String>,
}

/// A channel before and after the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedChannelView {
    /// Name.
    pub name: String,
    /// « Aujourd'hui : Modérateur ».
    pub before: String,
    /// « Ensuite : Membre, Raid ».
    pub after: String,
}

/// The question shown over the page, if any.
pub(super) fn view(
    panel: &AdminPanel,
    state: &ServerState,
    waits: bool,
    lang: Lang,
) -> Option<AdminQuestionView> {
    let asked = panel.question.as_ref()?;
    let named = Named { state, lang };
    let (title, lines, channels) = named.impact(&asked.impact);
    let renewed = asked.renewed.then(|| AgreementLabel::Renewed.text(lang));
    Some(AdminQuestionView {
        title,
        lines: renewed
            .map(str::to_owned)
            .into_iter()
            .chain(lines)
            .collect(),
        channels,
        agree: agree(asked.change.action, lang).to_owned(),
        // Nobody agrees to what is not shown.
        confirm: (!waits && asked.impact.kind != ImpactKind::Unknown)
            .then(|| Intent::Admin(asked.yes())),
    })
}

/// Name of the button that says yes.
fn agree(action: AdminAction, lang: Lang) -> &'static str {
    match action {
        AdminAction::MoveChannel => AgreementLabel::Move.text(lang),
        AdminAction::DeleteCategory | AdminAction::DeleteRole => CommonLabel::Delete.text(lang),
        // Every other name of a change reads as a confirmation.
        _ => CommonLabel::Confirm.text(lang),
    }
}

type Told = (String, Vec<String>, Vec<ChangedChannelsView>);

/// The server and the language that what the server lists is named in.
#[derive(Clone, Copy)]
struct Named<'a> {
    state: &'a ServerState,
    lang: Lang,
}

impl Named<'_> {
    /// The title, what is said first, then the channels.
    fn impact(self, impact: &Impact) -> Told {
        match &impact.kind {
            ImpactKind::Unknown => (self.say(AgreementText::Unknown), Vec::new(), Vec::new()),
            ImpactKind::Channels {
                opened,
                shortened,
                leaving,
            } => {
                let (title, channels) = self.channels(opened, shortened, *leaving);
                (title, Vec::new(), channels)
            }
            ImpactKind::RoleDeleted {
                role_id,
                holders,
                closed,
            } => {
                let first = closed.channels.as_slice().first();
                let shown = self.shown(closed.total, first.map(|change| change.channel_id));
                let heading = self.say(AgreementText::Closed(shown));
                (
                    self.say(AgreementText::DeleteRole(self.role_name(*role_id))),
                    vec![self.say(AgreementText::Holders(holders.get()))],
                    vec![self.seen(closed, Some(heading))],
                )
            }
        }
    }

    /// Channels seen by more people, then those kept for less time: the title
    /// says the first of the two that there is.
    fn channels(
        self,
        opened: &ViewChanges,
        shortened: &KeepChanges,
        leaving: CleanupCount,
    ) -> (String, Vec<ChangedChannelsView>) {
        let first = opened.channels.as_slice().first();
        let opens = (opened.total > 0).then(|| {
            let shown = self.shown(opened.total, first.map(|change| change.channel_id));
            self.say(AgreementText::Opened(shown))
        });
        let first = shortened.channels.as_slice().first();
        let shortens = (shortened.total > 0).then(|| {
            let shown = self.shown(shortened.total, first.map(|change| change.channel_id));
            self.say(AgreementText::Shortened(shown))
        });
        match (opens, shortens) {
            (Some(title), None) => (title, vec![self.seen(opened, None)]),
            (Some(title), Some(heading)) => {
                let kept = self.kept(shortened, Some(heading), leaving);
                (title, vec![self.seen(opened, None), kept])
            }
            (None, title) => (
                title.unwrap_or_default(),
                vec![self.kept(shortened, None, leaving)],
            ),
        }
    }

    fn seen(self, changes: &ViewChanges, heading: Option<String>) -> ChangedChannelsView {
        let listed = changes.channels.as_slice();
        let row = |change: &ViewChange| {
            let roles = |roles: &[RoleId]| self.roles(roles);
            self.row(
                change.channel_id,
                roles(change.before.as_slice()),
                roles(change.after.as_slice()),
            )
        };
        ChangedChannelsView {
            heading,
            rows: listed.iter().map(row).collect(),
            more: self.more(changes.total, listed.len()),
            leaving: None,
        }
    }

    fn kept(
        self,
        changes: &KeepChanges,
        heading: Option<String>,
        leaving: CleanupCount,
    ) -> ChangedChannelsView {
        let listed = changes.channels.as_slice();
        let row = |change: &KeepChange| {
            let (before, after) = (change.before, change.after);
            // A duration that stays is not said.
            let files = before.keep_files != after.keep_files;
            let messages = before.keep_messages != after.keep_messages;
            let long = |kept: Kept| {
                self.say(AgreementText::Kept {
                    files: files.then_some(kept.keep_files),
                    messages: messages.then_some(kept.keep_messages),
                })
            };
            self.row(change.channel_id, long(before), long(after))
        };
        ChangedChannelsView {
            heading,
            rows: listed.iter().map(row).collect(),
            more: self.more(changes.total, listed.len()),
            leaving: Some(self.say(AgreementText::Leaving(leaving))),
        }
    }

    fn row(self, channel: ChannelId, before: String, after: String) -> ChangedChannelView {
        ChangedChannelView {
            name: self.channel(channel),
            before: self.say(AgreementText::Today(before)),
            after: self.say(AgreementText::Then(after)),
        }
    }

    fn say(self, text: AgreementText) -> String {
        text.text(self.lang)
    }

    fn shown(self, total: u32, first: Option<ChannelId>) -> Shown {
        match first {
            Some(channel) if total == 1 => Shown::One(self.channel(channel)),
            Some(_) | None => Shown::Several(total),
        }
    }

    fn more(self, total: u32, listed: usize) -> Option<String> {
        let more = usize::try_from(total).ok()?.checked_sub(listed)?;
        let more = u32::try_from(more).ok().filter(|more| *more > 0)?;
        Some(self.say(AgreementText::More(more)))
    }

    fn channel(self, id: ChannelId) -> String {
        match self.state.channel(id) {
            Some(channel) => channel.name.to_string(),
            None => AgreementLabel::SomeChannel.text(self.lang).to_owned(),
        }
    }

    /// Whoever sees a channel, the admins left out: they always do.
    fn roles(self, roles: &[RoleId]) -> String {
        if roles.is_empty() {
            return AgreementLabel::AdminsAlone.text(self.lang).to_owned();
        }
        let names: Vec<String> = roles.iter().map(|role| self.role_name(*role)).collect();
        names.join(", ")
    }

    fn role_name(self, id: RoleId) -> String {
        match self.state.roles().get(id) {
            Some(role) => role.name.to_string(),
            None => AgreementLabel::SomeRole.text(self.lang).to_owned(),
        }
    }
}
