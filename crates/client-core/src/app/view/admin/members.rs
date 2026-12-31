//! "Members" tab of the administration menu on screen (F584 to F586): the
//! three groups, their rows and the ban being prepared.

use disvoice_protocol::{AvatarId, Ban, BanExpiry, OfflineMember, OnlineUser, UserId};

use crate::state::Role;

use super::super::super::arming::ArmTarget;
use super::super::super::inline_edit::EditTarget;
use super::super::super::intent::{
    AdminIntent, AdminMemberIntent, BanChoice, CardTarget, Intent, MemberList,
};
use super::super::super::last_seen::ago;
use super::super::super::model::AppModel;
use super::super::super::monogram::Monogram;
use super::super::super::panels::admin::{AdminPanel, BanDraft, role_select};
use super::super::{ActionView, ConfirmView, NameView, SelectView, field_view};
use super::member_types::{
    AdminMemberView, AdminMembersView, BanOption, BanView, BannedView, MemberCommandsView,
    MemberGroupView, MemberSearchView,
};
use crate::i18n::{
    AdminLabel, ConnectionText, GestureLabel, Lang, MemberCardLabel, MemberGroup, MembersLabel,
    MembersText, VoiceText,
};
use crate::state::ServerState;

/// Characters of the key shown for who never came.
const KEY_START: usize = 12;

/// What every row is made from.
struct Tab<'a> {
    model: &'a AppModel,
    panel: &'a AdminPanel,
    state: &'a ServerState,
    lang: Lang,
}

pub(super) fn tab(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> AdminMembersView {
    let tab = Tab {
        model,
        panel,
        state,
        lang: model.lang(),
    };
    AdminMembersView {
        search: tab.search(),
        online: tab.online(),
        offline: tab.offline(),
        banned: tab.banned(),
        failed: tab.failed(),
    }
}

fn act(action: AdminMemberIntent) -> Intent {
    Intent::Admin(AdminIntent::Members(action))
}

/// What the row of a member is made of, connected or not.
struct Known<'a> {
    user: UserId,
    nickname: &'a str,
    avatar: Option<&'a AvatarId>,
    role: Role,
}

impl Tab<'_> {
    fn action(&self, label: MembersLabel, action: AdminMemberIntent) -> ActionView {
        ActionView {
            label: label.text(self.lang).to_owned(),
            intent: act(action),
        }
    }

    fn search(&self) -> MemberSearchView {
        let text = &self.panel.members.search;
        let typed = !text.text().is_empty();
        MemberSearchView {
            field: field_view(text),
            clear: typed
                .then(|| self.action(MembersLabel::ClearSearch, AdminMemberIntent::ClearSearch)),
        }
    }

    fn failed(&self) -> Option<(String, ActionView)> {
        let error = self.panel.members.lists.failed()?.clone();
        let reason = ConnectionText::Request(error, self.model.zone).text(self.lang);
        Some((
            MembersText::LoadFailed(reason).text(self.lang),
            self.action(MembersLabel::Retry, AdminMemberIntent::Retry),
        ))
    }

    fn online(&self) -> MemberGroupView<AdminMemberView> {
        let online = self.panel.members.online(self.state);
        let rows: Vec<AdminMemberView> = online
            .into_iter()
            .map(|user| self.connected(user))
            .collect();
        MemberGroupView {
            title: MembersText::Group(MemberGroup::Online, rows.len() as u64).text(self.lang),
            rows,
            note: None,
            more: None,
        }
    }

    fn offline(&self) -> MemberGroupView<AdminMemberView> {
        let members = &self.panel.members;
        let group = members.offline(self.state);
        let more = members
            .lists
            .shown()
            .is_some_and(|lists| lists.offline.more());
        let rows: Vec<AdminMemberView> = group.rows.into_iter().map(|row| self.gone(row)).collect();
        let empty = group.total.is_some() && rows.is_empty() && !more;
        let nobody = match members.query() {
            None => Some(MembersLabel::NobodyOffline),
            // Said once, when no group has anybody.
            Some(_) => self.found_nobody_else().then_some(MembersLabel::NoMatch),
        };
        let nobody = nobody.filter(|_| empty);
        let mut view = self.pages(
            (MemberGroup::Offline, MemberList::Offline),
            rows,
            group.total,
            more,
        );
        view.note = view
            .note
            .or(nobody.map(|label| label.text(self.lang).to_owned()));
        view
    }

    /// Nobody connected nor banned answers the search.
    fn found_nobody_else(&self) -> bool {
        let members = &self.panel.members;
        members.online(self.state).is_empty() && members.banned(self.state).rows.is_empty()
    }

    /// Absent when nobody is banned, or found.
    fn banned(&self) -> Option<MemberGroupView<BannedView>> {
        let members = &self.panel.members;
        let group = members.banned(self.state);
        let more = members.lists.shown().is_some_and(|lists| lists.bans.more());
        let rows: Vec<BannedView> = group
            .rows
            .into_iter()
            .map(|ban| self.ban_row(ban))
            .collect();
        if rows.is_empty() && group.total.is_none_or(|total| total == 0) {
            return None;
        }
        let list = (MemberGroup::Banned, MemberList::Bans);
        Some(self.pages(list, rows, group.total, more))
    }

    /// A group read page after page.
    fn pages<R>(
        &self,
        (group, list): (MemberGroup, MemberList),
        rows: Vec<R>,
        total: Option<u64>,
        more: bool,
    ) -> MemberGroupView<R> {
        let lists = &self.panel.members.lists;
        // Without an answer there is nothing to wait for once it failed.
        let first = total.is_none() && lists.failed().is_none();
        let loading = first || lists.reads_more(list);
        let title = match total {
            Some(total) => MembersText::Group(group, total).text(self.lang),
            None => MembersLabel::Group(group).text(self.lang).to_owned(),
        };
        MemberGroupView {
            title,
            rows,
            note: loading.then(|| MembersLabel::Loading.text(self.lang).to_owned()),
            more: (total.is_some() && more && !loading && lists.failed().is_none())
                .then(|| self.action(MembersLabel::More, AdminMemberIntent::SeeMore(list))),
        }
    }

    fn connected(&self, user: &OnlineUser) -> AdminMemberView {
        let mut row = self.row(Known {
            user: user.user_id,
            nickname: user.nickname.as_str(),
            avatar: user.avatar.as_ref(),
            role: Role::of(&user.standing),
        });
        if let Some(commands) = row.commands.as_mut() {
            commands.kick = Some(self.kick(user.user_id));
        }
        row
    }

    fn gone(&self, member: &OfflineMember) -> AdminMemberView {
        let now = self.model.storage.clock.date();
        let seen = member.last_seen;
        let seen = seen.and_then(|then| ago(then, now, self.model.zone));
        AdminMemberView {
            seen: seen.map(|ago| MembersText::Seen(ago).text(self.lang)),
            ..self.row(Known {
                user: member.user_id,
                nickname: member.nickname.as_str(),
                avatar: member.avatar.as_ref(),
                role: Role::of(&member.standing),
            })
        }
    }

    fn row(&self, known: Known<'_>) -> AdminMemberView {
        let (server, user) = (self.panel.server, known.user);
        let me = user == self.state.user_id();
        let draft = self.panel.members.ban.as_ref();
        AdminMemberView {
            id: user,
            card: CardTarget::new(server, user),
            name: self.name(&known, me),
            monogram: Monogram::of(known.nickname),
            photo: self
                .model
                .photo_key(self.state, (server, user), known.avatar),
            seen: None,
            me: me.then(|| {
                let role = MemberCardLabel::Role(known.role).text(self.lang);
                VoiceText::Me(role.to_owned()).text(self.lang)
            }),
            commands: (!me).then(|| MemberCommandsView {
                role: self.role(&known),
                kick: None,
                ban: self.action(MembersLabel::Ban, AdminMemberIntent::StartBan(user)),
            }),
            ban: draft
                .filter(|draft| draft.user == user && !me)
                .map(|draft| ban_view(draft, self.lang)),
        }
    }

    /// The nickname and its pencil. Under a card, which has the same field,
    /// or a question, the row only shows the name.
    fn name(&self, known: &Known<'_>, me: bool) -> NameView {
        let nickname = known.nickname.to_owned();
        if me {
            return NameView::plain(nickname);
        }
        let hint = MemberCardLabel::Rename.text(self.lang).to_owned();
        let target = EditTarget::Nickname(self.panel.server, known.user);
        let mut name = self.model.name_view(nickname, target, Some(hint));
        if self.panel.covered() {
            name.editing = None;
        }
        name
    }

    fn role(&self, known: &Known<'_>) -> SelectView {
        self.model.select(
            role_select(known.user),
            MembersLabel::Role.text(self.lang),
            &known.role,
            [Role::Member, Role::Admin],
            |role| MemberCardLabel::Role(*role).text(self.lang).to_owned(),
            |role| act(AdminMemberIntent::SetRole(known.user, role)),
        )
    }

    fn kick(&self, user: UserId) -> ConfirmView {
        let label = AdminLabel::KickButton.text(self.lang);
        let question = GestureLabel::KickQuestion.text(self.lang);
        let hint = MemberCardLabel::KickHint.text(self.lang);
        let target = ArmTarget::Kick(self.panel.server, user);
        self.model.confirm_view(target, (label, question, hint))
    }

    fn ban_row(&self, ban: &Ban) -> BannedView {
        let server = self.panel.server;
        let member = ban.member.as_ref();
        let key = ban.public_key.to_hex();
        let start = key.get(..KEY_START).unwrap_or(&key).to_owned();
        let name = match member {
            Some(member) => member.nickname.to_string(),
            None => MembersText::Key(start.clone()).text(self.lang),
        };
        BannedView {
            key: ban.public_key,
            card: member.map(|member| CardTarget::new(server, member.user_id)),
            monogram: Monogram::of(if member.is_some() { &name } else { &start }),
            photo: member.and_then(|member| {
                let place = (server, member.user_id);
                self.model
                    .photo_key(self.state, place, member.avatar.as_ref())
            }),
            name,
            until: match ban.expiry {
                BanExpiry::Permanent => MembersLabel::Forever.text(self.lang).to_owned(),
                BanExpiry::Until { at } => {
                    MembersText::Until(self.model.zone.format_in(at, self.lang)).text(self.lang)
                }
            },
            lift: self.action(
                MembersLabel::LiftBan,
                AdminMemberIntent::LiftBan(ban.public_key),
            ),
        }
    }
}

fn ban_view(draft: &BanDraft, lang: Lang) -> BanView {
    BanView {
        choices: BanChoice::ALL
            .into_iter()
            .map(|choice| BanOption {
                choice,
                label: AdminLabel::BanChoice(choice).text(lang).to_owned(),
                selected: draft.choice == choice,
            })
            .collect(),
        custom: (draft.choice == BanChoice::Custom).then(|| field_view(&draft.custom)),
        error: draft
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
    }
}
