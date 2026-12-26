//! Direct messages and groups disabled live by the server (F340): what
//! goes away at once, what stays, the list asked again.

use disvoice_protocol::{DirectEvent, FeatureState, ServerFeatures, ServerMessage};

use super::super::{ANNONCES, BOB, Harness, channel};
use super::groups::{GROUP, in_group, our_group, pick, picker};
use super::{BOB_PLACE, SERVER, asked_page, listed, open, place, with_bob};
use crate::app::intent::{DirectIntent, Intent};

fn changed(
    harness: &mut Harness,
    direct: FeatureState,
    groups: FeatureState,
) -> Vec<crate::app::command::Command> {
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
            features: ServerFeatures {
                playback: FeatureState::Enabled,
                music: FeatureState::Disabled,
                direct_messages: direct,
                groups,
                server_photo: FeatureState::Enabled,
                link_previews: FeatureState::Disabled,
            },
        }),
    )
}

fn shown(harness: &Harness) -> Option<disvoice_protocol::ChannelId> {
    harness.server_view().chat().map(|chat| chat.id)
}

/// F340: direct messages disabled while our conversation is displayed:
/// the section and its "+" go, the conversation closes for the first
/// channel; enabled again, the list is asked again.
#[test]
fn disabled_direct_messages_close_the_displayed_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let commands = changed(&mut harness, FeatureState::Disabled, FeatureState::Enabled);
    assert_eq!(asked_page(&commands), None, "nothing to ask");
    assert!(harness.server_view().direct.is_none(), "section gone");
    assert_eq!(shown(&harness), Some(channel(ANNONCES)));
    open(&mut harness, BOB_PLACE);
    assert_eq!(shown(&harness), Some(channel(ANNONCES)), "no way back");
    assert!(
        harness
            .intent(Intent::Direct(DirectIntent::NewConversation))
            .is_empty()
    );
    assert!(harness.model.picker().is_none(), "no picker");

    let commands = changed(&mut harness, FeatureState::Enabled, FeatureState::Enabled);
    assert_eq!(asked_page(&commands), Some(None), "first page again");
    assert!(harness.server_view().direct.is_some());
}

/// F340: groups disabled while our group is displayed: it goes and
/// closes, our direct message stays; the picker then ticks one member at
/// most, no group being created.
#[test]
fn disabled_groups_leave_the_direct_messages() {
    let mut harness = listed(vec![with_bob(2_000, false), our_group(super::super::ME)]);
    open(&mut harness, GROUP);
    changed(&mut harness, FeatureState::Enabled, FeatureState::Disabled);
    let names = super::names(&super::section(&harness));
    assert_eq!(names, ["bob"]);
    assert_eq!(shown(&harness), Some(channel(ANNONCES)));
    super::groups::online(&mut harness, BOB, "bob");
    super::groups::online(&mut harness, 3, "carl");
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    pick(&mut harness, BOB);
    pick(&mut harness, 3);
    let shown = picker(&harness);
    let ticked: Vec<_> = shown.rows.iter().filter(|row| row.ticked).collect();
    assert_eq!(ticked.len(), 1, "one member at most");
    assert_eq!(ticked[0].name, "bob");
    assert_eq!(shown.error, None, "no group too large to speak of");
}

/// F340: the picker of a group to add to closes when groups are
/// disabled.
#[test]
fn disabled_groups_close_the_picker_of_a_group() {
    let mut harness = in_group(super::super::ME);
    harness.intent(Intent::Direct(DirectIntent::AddParticipants(place(GROUP))));
    assert!(harness.model.picker().is_some());
    changed(&mut harness, FeatureState::Enabled, FeatureState::Disabled);
    assert!(harness.model.picker().is_none());
}

/// F340: our conversation visited, then direct messages switched off and
/// on again: its history, thrown away, is asked again when it is
/// reopened.
#[test]
fn a_returning_conversation_asks_its_history_again() {
    use disvoice_protocol::{HistoryState, RequestId};
    let mut harness = listed(vec![with_bob(2_000, false)]);
    let first = open(&mut harness, BOB_PLACE);
    assert!(super::super::history::history_request(&first).is_some());
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    changed(&mut harness, FeatureState::Disabled, FeatureState::Enabled);
    changed(&mut harness, FeatureState::Enabled, FeatureState::Enabled);
    let page = ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(4),
        conversations: disvoice_protocol::ConversationList::new(vec![with_bob(2_000, false)])
            .unwrap(),
        state: HistoryState::Complete,
    });
    super::answer(
        &mut harness,
        crate::app::command::Asked::Conversations,
        page,
    );
    let again = open(&mut harness, BOB_PLACE);
    let asked = super::super::history::history_request(&again);
    assert_eq!(asked.map(|(place, _)| place), Some(place(BOB_PLACE)));
}

/// F340: two members ticked for a group, then groups switched off: the
/// picker closes rather than make a group.
#[test]
fn switching_groups_off_closes_a_picker_with_two_ticked() {
    let mut harness = listed(Vec::new());
    super::groups::online(&mut harness, BOB, "bob");
    super::groups::online(&mut harness, 3, "carl");
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    pick(&mut harness, BOB);
    pick(&mut harness, 3);
    changed(&mut harness, FeatureState::Enabled, FeatureState::Disabled);
    assert!(harness.model.picker().is_none());
}

/// F340: a message in flight when direct messages are switched off,
/// refused: its text does not land in the channel now shown; it waits in
/// its own place.
#[test]
fn a_refused_direct_message_stays_out_of_the_channel_shown() {
    use crate::app::command::Purpose;
    use crate::app::intent::Field;
    use crate::servers::RequestError;
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    harness.intent(Intent::Edit(Field::Composer, "secret".into()));
    let commands = harness.intent(Intent::SendDraft);
    let purpose = commands
        .iter()
        .find_map(|command| match command {
            crate::app::command::Command::Request { purpose, .. } => Some(purpose.clone()),
            _ => None,
        })
        .expect("sent");
    assert!(matches!(purpose, Purpose::Send(..)));
    changed(&mut harness, FeatureState::Disabled, FeatureState::Enabled);
    let refused = RequestError::Rejected(disvoice_protocol::ErrorCode::DirectMessagesDisabled);
    harness
        .model
        .request_answered(SERVER, purpose, Err(refused), &harness.states);
    let chat = harness.server_view().chat().cloned().expect("a channel");
    assert_eq!(chat.id, channel(ANNONCES));
    assert_eq!(chat.composer.draft.text, "", "not in a public channel");
}
