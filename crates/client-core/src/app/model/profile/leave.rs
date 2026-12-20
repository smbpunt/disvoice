//! Leaving a field of the "Profile" tab saves it (F376): the field the
//! interface says the focus left, and what is typed and not sent when an
//! action takes the tab away (closed, another tab, another server shown).
//! The tab gone, a refusal goes to the banner.

use disvoice_protocol::{FeatureState, UserId};

use super::super::super::command::Command;
use super::super::super::field_text::Changes;
use super::super::super::intent::Field;
use super::super::super::panels::profile::{
    MyProfile, PartState, ProfileField, ProfilePage, ProfilePart,
};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::page_shown;
use super::save::{Change, save, typed_change};
use crate::servers::ServerId;

/// What is typed and not sent for the shown server, before an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    server: ServerId,
    me: UserId,
    changes: Vec<(ProfilePart, Change)>,
}

impl AppModel {
    /// The focus left `field`: the nickname or the tagline is saved, if it
    /// changed.
    pub(in crate::app::model) fn field_left(
        &mut self,
        field: Field,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match ProfileField::of(field) {
            Some(ProfileField::Nickname) => self.save_nickname(states),
            Some(ProfileField::Tagline) => self.save_tagline(states),
            Some(ProfileField::IdentityPath | ProfileField::Link) | None => Vec::new(),
        }
    }

    /// The nickname and tagline typed and not sent on the shown server,
    /// as they would be sent; `None` when there are none.
    pub(in crate::app::model) fn profile_draft(&self, states: &dyn ServerStates) -> Option<Draft> {
        let (server, mine) = page_shown(self.panel.as_ref())?.mine.as_ref()?;
        let me = states.state(*server)?.user_id();
        let changes: Vec<(ProfilePart, Change)> = [ProfilePart::Nickname, ProfilePart::Tagline]
            .into_iter()
            .filter_map(|part| Some((part, pending(mine, part)?)))
            .collect();
        (!changes.is_empty()).then_some(Draft {
            server: *server,
            me,
            changes,
        })
    }

    /// After an action: if the tab no longer shows the server of `draft`,
    /// what was typed is sent, its refusal said in the banner.
    pub(in crate::app::model) fn profile_left(
        &mut self,
        draft: Option<Draft>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(Draft {
            server,
            me,
            changes,
        }) = draft
        else {
            return Vec::new();
        };
        let shown = page_shown(self.panel.as_ref()).and_then(ProfilePage::server);
        let online = self.slot(server).is_some_and(super::super::Slot::is_online);
        if shown == Some(server) || !online || states.state(server).is_none() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        for (part, change) in changes {
            match change {
                Change::Same => {}
                Change::Refused(why) => self.part_answered(server, part, PartState::Failed(why)),
                Change::Send(value) => commands.push(save(server, value.request(me), part)),
            }
        }
        commands
    }
}

/// The change typed in the field of `part`, if it is modified and the
/// part enabled; compared with the value on its way, if any.
fn pending(mine: &MyProfile, part: ProfilePart) -> Option<Change> {
    let (field, enabled) = match part {
        ProfilePart::Nickname => (&mine.nickname, FeatureState::Enabled),
        ProfilePart::Tagline => (&mine.tagline, mine.features.taglines),
        ProfilePart::Links | ProfilePart::Photo | ProfilePart::RemovePhoto => return None,
    };
    if field.changes() == Changes::Untouched || enabled == FeatureState::Disabled {
        return None;
    }
    typed_change(mine, part)
}
