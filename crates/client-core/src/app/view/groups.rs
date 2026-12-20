//! Groups on screen (F318 to F321, F331): the member picker, the window
//! of a group's name, the questions before leaving and before removing
//! someone, what the header of a group offers (add, rename, leave) and
//! the menu of a participant (remove).

use disvoice_protocol::{ConversationKind, DirectAvailability, UserId};

use super::super::intent::{DirectIntent, Intent, ParticipantIntent};
use super::super::model::AppModel;
use super::super::model::groups::{GroupName, GroupPanel};
use super::super::model::member_picker::{Found, MemberPicker, PickFor};
use super::super::model::participant_menu::may_remove;
use super::super::model::photos::PhotoKey;
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::{FieldView, MemberMenuView, ModalView, field_view};
use crate::i18n::{CommonLabel, ConnectionText, DirectText, GroupLabel, GroupText, Lang};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::conversations::ListedConversation;

/// The member picker (F321).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPickerView {
    /// « Nouvelle conversation » or « Ajouter au groupe ».
    pub title: String,
    /// The sentence on encryption, at the top of the picker of "+" (F331).
    pub notice: Option<String>,
    /// The nickname searched.
    pub query: FieldView,
    /// Placeholder of the search.
    pub placeholder: String,
    /// The members shown: online, or found.
    pub rows: Vec<PickRowView>,
    /// Nobody to show, or the search on its way.
    pub empty: Option<String>,
    /// A tenth member refused (F318).
    pub error: Option<String>,
    /// « Annuler ».
    pub cancel: (String, Intent),
    /// « Écrire », « Créer le groupe » or « Ajouter », once someone is
    /// ticked.
    pub confirm: Option<(String, Intent)>,
}

/// A member of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickRowView {
    /// Member.
    pub user: UserId,
    /// Nickname.
    pub name: String,
    /// Initials and tint (F160).
    pub monogram: Monogram,
    /// Picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// Ticked.
    pub ticked: bool,
    /// A click ticks or unticks; `None` when the member cannot be
    /// written to (F332, F339).
    pub action: Option<Intent>,
    /// Why they cannot: « {pseudo} n'accepte pas les messages privés. »
    /// or « Vous ne pouvez plus écrire à {pseudo}. ».
    pub why: Option<String>,
}

/// The window of a group's name (F318).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupNameView {
    /// « Nom du groupe ».
    pub title: String,
    /// The name typed.
    pub name: FieldView,
    /// « Sans nom »: empty, the group has none.
    pub placeholder: String,
    /// The name refused.
    pub error: Option<String>,
    /// « Annuler ».
    pub cancel: (String, Intent),
    /// « Renommer ».
    pub confirm: (String, Intent),
}

/// "Leave this group?" (F319).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaveGroupView {
    /// The question.
    pub question: String,
    /// « Annuler »: nothing is sent.
    pub cancel: (String, Intent),
    /// « Quitter ».
    pub confirm: (String, Intent),
}

/// "Remove {nickname} from the group?" (F380).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveParticipantView {
    /// The question.
    pub question: String,
    /// « Annuler »: nothing is sent.
    pub cancel: (String, Intent),
    /// « Retirer ».
    pub confirm: (String, Intent),
}

/// What the header of a displayed group offers (F379).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupActionsView {
    /// « Ajouter », to its manager while the group has room.
    pub add: Option<(String, Intent)>,
    /// The pencil beside the name, to its manager: its tooltip,
    /// « Renommer », and the intent that opens the name window.
    pub rename: Option<(String, Intent)>,
    /// « Quitter le groupe », to everyone.
    pub leave: (String, Intent),
}

/// The open panel of the groups.
pub(super) fn panel(
    model: &AppModel,
    panel: &GroupPanel,
    states: &dyn ServerStates,
) -> Option<ModalView> {
    match panel {
        GroupPanel::Pick(picker) => {
            let state = states.state(picker.server)?;
            Some(ModalView::MemberPicker(Box::new(picker_view(
                model, picker, state,
            ))))
        }
        GroupPanel::Name(name) => Some(ModalView::GroupName(name_view(name, model.lang()))),
    }
}

fn picker_view(model: &AppModel, picker: &MemberPicker, state: &ServerState) -> MemberPickerView {
    let lang = model.lang();
    let rows = pick_rows(model, picker, state);
    let empty = match (&picker.found, rows.is_empty()) {
        (Found::Failed(error), _) => {
            Some(ConnectionText::Request(error.clone(), model.zone).text(lang))
        }
        (Found::Searching, _) => Some(GroupLabel::Searching.text(lang).to_owned()),
        (Found::Online, true) => Some(GroupLabel::NobodyOnline.text(lang).to_owned()),
        (Found::Matches(_), true) => Some(GroupLabel::NoMatch.text(lang).to_owned()),
        (Found::Online | Found::Matches(_), false) => None,
    };
    let (title, notice) = match picker.purpose {
        PickFor::New => (GroupLabel::NewConversation, Some(GroupLabel::NotEncrypted)),
        PickFor::Add(_) => (GroupLabel::AddTitle, None),
    };
    let confirm = match (picker.purpose, picker.chosen.len()) {
        (_, 0) => None,
        (PickFor::New, 1) => Some(GroupLabel::Write),
        (PickFor::New, _) => Some(GroupLabel::CreateGroup),
        (PickFor::Add(_), _) => Some(GroupLabel::Add),
    };
    MemberPickerView {
        title: title.text(lang).to_owned(),
        notice: notice.map(|notice| notice.text(lang).to_owned()),
        query: field_view(&picker.query),
        placeholder: GroupLabel::SearchPlaceholder.text(lang).to_owned(),
        rows,
        empty,
        error: picker
            .full
            .then(|| GroupLabel::GroupFull.text(lang).to_owned()),
        cancel: cancel(lang),
        confirm: confirm.map(|label| {
            (
                label.text(lang).to_owned(),
                Intent::Direct(DirectIntent::ConfirmPick),
            )
        }),
    }
}

/// The members shown, with their tick.
fn pick_rows(model: &AppModel, picker: &MemberPicker, state: &ServerState) -> Vec<PickRowView> {
    picker
        .candidates(state)
        .into_iter()
        .map(|candidate| {
            let name = candidate.nickname.to_string();
            let why = match candidate.direct {
                None | Some(DirectAvailability::Available) => None,
                Some(DirectAvailability::Refused) => Some(DirectText::Refuses(name.clone())),
                Some(DirectAvailability::Banned) => Some(DirectText::CannotWrite(name.clone())),
            };
            PickRowView {
                user: candidate.user,
                monogram: Monogram::of(&name),
                photo: model.photo_key(
                    state,
                    (picker.server, candidate.user),
                    candidate.avatar.as_ref(),
                ),
                name,
                ticked: picker.ticked(candidate.user),
                action: candidate
                    .tickable()
                    .then_some(Intent::Direct(DirectIntent::Pick(candidate.user))),
                why: why.map(|why| why.text(model.lang())),
            }
        })
        .collect()
}

fn name_view(name: &GroupName, lang: Lang) -> GroupNameView {
    GroupNameView {
        title: GroupLabel::NameTitle.text(lang).to_owned(),
        name: field_view(&name.name),
        placeholder: GroupLabel::NamePlaceholder.text(lang).to_owned(),
        error: name
            .invalid
            .then(|| GroupLabel::NameInvalid.text(lang).to_owned()),
        cancel: cancel(lang),
        confirm: (
            GroupLabel::Rename.text(lang).to_owned(),
            Intent::Direct(DirectIntent::ConfirmRename),
        ),
    }
}

/// "Leave this group?" (F319).
pub(super) fn leave(lang: Lang) -> LeaveGroupView {
    LeaveGroupView {
        question: GroupLabel::LeaveQuestion.text(lang).to_owned(),
        cancel: cancel(lang),
        confirm: (
            GroupLabel::LeaveConfirm.text(lang).to_owned(),
            Intent::Direct(DirectIntent::ConfirmLeave),
        ),
    }
}

fn cancel(lang: Lang) -> (String, Intent) {
    (CommonLabel::Cancel.text(lang).to_owned(), Intent::Cancel)
}

/// What the header of a displayed group offers; `None` for a direct
/// message. The manager's actions only for them (F318): the server
/// refuses them to anyone else anyway.
pub(super) fn actions(
    lang: Lang,
    state: &ServerState,
    conversation: &ListedConversation,
    online: bool,
) -> Option<GroupActionsView> {
    if conversation.kind() != ConversationKind::Group || !online {
        return None;
    }
    let id = conversation.id();
    let manages = conversation.managed_by(state.user_id());
    let room = conversation.participants().len() < disvoice_protocol::MAX_CONVERSATION_PARTICIPANTS;
    Some(GroupActionsView {
        add: (manages && room).then(|| {
            (
                GroupLabel::Add.text(lang).to_owned(),
                Intent::Direct(DirectIntent::AddParticipants(id)),
            )
        }),
        rename: manages.then(|| {
            (
                GroupLabel::Rename.text(lang).to_owned(),
                Intent::Direct(DirectIntent::Rename(id)),
            )
        }),
        leave: (
            GroupLabel::Leave.text(lang).to_owned(),
            Intent::Direct(DirectIntent::Leave(id)),
        ),
    })
}

/// "Remove {nickname} from the group?" (F380); « Annuler » sends nothing.
pub(super) fn remove_question(lang: Lang, nickname: String) -> RemoveParticipantView {
    RemoveParticipantView {
        question: GroupText::RemoveQuestion(nickname).text(lang),
        cancel: cancel(lang),
        confirm: (
            GroupLabel::Remove.text(lang).to_owned(),
            Intent::Direct(DirectIntent::Participant(ParticipantIntent::ConfirmRemove)),
        ),
    }
}

/// The menu of a participant, for the manager, never on themself
/// (F380): open by a right click, then « Retirer du groupe ».
pub(super) fn participant_menu(
    model: &AppModel,
    state: &ServerState,
    (server, conversation, user): (ServerId, &ListedConversation, UserId),
    online: bool,
) -> Option<MemberMenuView> {
    if !online || !may_remove(state, conversation, user) {
        return None;
    }
    let id = conversation.id();
    let open = model.direct.participant_menu == Some((server, id, user));
    Some(MemberMenuView {
        open: Intent::Direct(DirectIntent::Participant(ParticipantIntent::OpenMenu(
            id, user,
        ))),
        remove: open.then(|| {
            (
                GroupLabel::RemoveFromGroup.text(model.lang()).to_owned(),
                Intent::Direct(DirectIntent::Participant(ParticipantIntent::Remove(
                    id, user,
                ))),
            )
        }),
    })
}
