//! The direct messages part of the "Profile" tab (F335, F339): « Refuser
//! les messages privés » beside the sentence on encryption (F331), and
//! « Membres bloqués », each with « Débloquer ». Both as the server
//! holds them: the box is what it last acknowledged, the list what it
//! last gave, without those unblocked since.

use disvoice_protocol::{DirectPolicy, UserId};

use super::super::super::intent::{DirectIntent, Intent, ProfileIntent};
use super::super::super::model::AppModel;
use super::super::super::model::photos::PhotoKey;
use super::super::super::monogram::Monogram;
use super::super::super::panels::direct::{BlockedReading, DirectPart};
use super::super::ActionView;
use super::{PartView, part};
use crate::i18n::{DirectLabel, GroupLabel, Lang};
use crate::servers::ServerId;
use crate::state::ServerState;

/// My direct messages on the chosen server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectPartView {
    /// « Refuser les messages privés ».
    pub refuse: RefuseView,
    /// « Membres bloqués ».
    pub blocked_title: String,
    /// The list, as read.
    pub blocked: BlockedView,
}

/// « Refuser les messages privés » (F339).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefuseView {
    /// Label of the box.
    pub label: String,
    /// Checked, as the server holds it.
    pub on: bool,
    /// A click checks or unchecks; `None` while saving or disconnected.
    pub toggle: Option<Intent>,
    /// The sentence on encryption, beside it (F331).
    pub notice: String,
    /// Saving.
    pub state: PartView,
}

/// « Membres bloqués », as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockedView {
    /// Being read.
    Loading,
    /// Not read, and why.
    Failed(String),
    /// Read.
    Read {
        /// The members, by nickname.
        rows: Vec<BlockedRowView>,
        /// « Aucun membre bloqué. » when there is none.
        empty: Option<String>,
    },
}

/// A blocked member (F335).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedRowView {
    /// Member.
    pub user: UserId,
    /// Nickname of the moment.
    pub name: String,
    /// Initials and tint (F160).
    pub monogram: Monogram,
    /// Picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// « Débloquer ».
    pub unblock: ActionView,
}

/// The part, for `server` whose state is `state`.
pub(super) fn view(
    model: &AppModel,
    (server, state): (ServerId, &ServerState),
    direct: &DirectPart,
    online: bool,
) -> DirectPartView {
    let lang = model.lang();
    let saving = direct.policy == super::PartState::Saving;
    DirectPartView {
        refuse: RefuseView {
            label: DirectLabel::RefuseDirect.text(lang).to_owned(),
            on: state.direct_policy() == DirectPolicy::Nobody,
            toggle: (online && !saving)
                .then_some(Intent::Profile(ProfileIntent::ToggleRefuseDirect)),
            notice: GroupLabel::NotEncrypted.text(lang).to_owned(),
            state: part(model, &direct.policy),
        },
        blocked_title: DirectLabel::BlockedTitle.text(lang).to_owned(),
        blocked: blocked(model, (server, state), &direct.blocked, lang),
    }
}

fn blocked(
    model: &AppModel,
    (server, state): (ServerId, &ServerState),
    reading: &BlockedReading,
    lang: Lang,
) -> BlockedView {
    let users = match reading {
        BlockedReading::Pending => return BlockedView::Loading,
        BlockedReading::Failed(why) => return BlockedView::Failed(why.text(lang).to_owned()),
        BlockedReading::Read(users) => users,
    };
    let rows: Vec<BlockedRowView> = users
        .iter()
        .filter(|user| state.blocks(user.user_id))
        .map(|user| {
            let name = state
                .nickname_of(user.user_id)
                .unwrap_or(&user.nickname)
                .to_string();
            BlockedRowView {
                user: user.user_id,
                monogram: Monogram::of(&name),
                photo: model.photo_key(state, (server, user.user_id), user.avatar.as_ref()),
                name,
                unblock: ActionView {
                    label: DirectLabel::Unblock.text(lang).to_owned(),
                    intent: Intent::Direct(DirectIntent::Unblock(server, user.user_id)),
                },
            }
        })
        .collect();
    BlockedView::Read {
        empty: rows
            .is_empty()
            .then(|| DirectLabel::NoneBlocked.text(lang).to_owned()),
        rows,
    }
}
