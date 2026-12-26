//! Ordinary home (F168 to F170): strip of six figures, cards of the
//! active servers and "Talking about you", conversations included
//! (F324).

use disvoice_protocol::{ChannelFormatting, ChannelId};

use super::super::home::live::busiest;
use super::super::home::mentions::{mention_entries, shown};
use super::super::home::{self, Activity, Summary};
use super::super::intent::CardTarget;
use super::super::model::bodies::excerpts::excerpt;
use super::super::model::bodies::marked::marked;
use super::super::model::replies::last_unread_notice;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::excerpt::{first_file, or_file, parts, shown_of};
use super::home::{Online, voice_rooms};
use super::{
    BusyHomeView, CardVoiceView, FigureView, HomeCardView, HomeFigure, MentionEntryView,
    MentionMessageView, badge, server_items,
};
use crate::i18n::{DirectText, WelcomeText};
use crate::state::shown::written;
use crate::state::{PlaceInfo, ServerState};

/// Ordinary home, under the title `title`.
pub(super) fn view(
    model: &AppModel,
    online: &[Online],
    summary: Summary,
    title: String,
) -> BusyHomeView {
    let lang = model.lang();
    let active = online
        .iter()
        .map(|(slot, state, activity)| ((*slot, *state), *activity))
        .collect();
    let (mentions, hidden) = mentions(model, online);
    BusyHomeView {
        title,
        figures: figures(online, summary),
        cards: home::most_active(active)
            .into_iter()
            .map(|((slot, state), activity)| card(model, (slot, state), activity))
            .collect(),
        mentions,
        more_mentions: (hidden > 0).then(|| WelcomeText::MoreMentions(hidden).text(lang)),
    }
}

/// The six figures, over connected servers only (F168, F324).
fn figures(online: &[Online], summary: Summary) -> Vec<FigureView> {
    let total = summary.total;
    let in_voice: usize = online
        .iter()
        .map(|(_, state, _)| home::in_voice(state))
        .sum();
    let figure = |figure, value, alert| FigureView {
        figure,
        value,
        alert,
    };
    // An unread direct message is personal everywhere but in this figure,
    // where only a real `@nickname` counts.
    let named = total.personal.saturating_sub(total.direct) + total.direct_mentions;
    vec![
        figure(HomeFigure::Unread, total.unread, false),
        figure(HomeFigure::PersonalMentions, named, named > 0),
        figure(HomeFigure::DirectMessages, total.direct, total.direct > 0),
        figure(HomeFigure::EveryoneMentions, total.everyone, false),
        figure(HomeFigure::ActiveServers, summary.active_servers, false),
        figure(HomeFigure::InVoice, in_voice as u64, false),
    ]
}

/// Card of an active server (F169).
fn card(
    model: &AppModel,
    (slot, state): (&Slot, &ServerState),
    activity: Activity,
) -> HomeCardView {
    let lang = model.lang();
    let name = server_items::name(slot, Some(state));
    HomeCardView {
        server: slot.id,
        monogram: Monogram::of(&name),
        photo: model.server_photo_key(slot, Some(state)),
        name,
        online: super::server::online(state, lang),
        unread: WelcomeText::Unread(activity.unread).text(lang),
        mentions: badge(activity.mentions()),
        voice: busiest(voice_rooms(state)).map(|((channel, room), count)| CardVoiceView {
            channel,
            text: WelcomeText::RoomInVoice(room, count).text(lang),
        }),
    }
}

/// Shown entries of "Talking about you" and number of hidden ones (F170).
fn mentions(model: &AppModel, online: &[Online]) -> (Vec<MentionEntryView>, usize) {
    let channels = online
        .iter()
        .flat_map(|(slot, state, _)| {
            home::places_in_list_order(state, model.counting(slot.id))
                .into_iter()
                .map(|(channel, activity)| ((*slot, *state, channel), activity))
        })
        .collect();
    let (entries, hidden) = shown(mention_entries(channels), model.home.expanded);
    let entries = entries
        .into_iter()
        .map(|((slot, state, channel), activity)| {
            mention_entry(model, slot, state, channel, activity)
        })
        .collect();
    (entries, hidden)
}

/// Entry of a room, with its last message that mentions me if it
/// was received since launch.
fn mention_entry(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    channel: ChannelId,
    activity: Activity,
) -> MentionEntryView {
    let lang = model.lang();
    let server = server_items::name(slot, Some(state));
    let place = state.place(channel);
    let formatting = place.map_or(ChannelFormatting::Enabled, PlaceInfo::formatting);
    let place = match place {
        Some(PlaceInfo::Conversation(conversation)) => {
            DirectText::Place(server.clone(), super::direct::name(state, conversation)).text(lang)
        }
        Some(PlaceInfo::Channel(info)) => {
            WelcomeText::Place(server.clone(), info.name.to_string()).text(lang)
        }
        None => WelcomeText::Place(server.clone(), String::new()).text(lang),
    };
    let notice = last_unread_notice(state, channel, model.notifications.prefs.replies);
    // The author's picture, or the server's tile when the message is not
    // known (F363).
    let photo = match notice {
        Some(message) => model.photo_key(
            state,
            (slot.id, message.author_id),
            message.author_avatar.as_ref(),
        ),
        None => model.server_photo_key(slot, Some(state)),
    };
    let message = notice.map(|message| {
        let (body, spans) = written(&message.content);
        let source = marked(body, spans);
        let displayed = shown_of(state, message);
        MentionMessageView {
            author: message.author_nickname.to_string(),
            author_card: CardTarget::new(slot.id, message.author_id),
            time: model.zone.format_in(message.created_at, lang),
            text: or_file(
                parts(&excerpt(&source, formatting), &displayed),
                body,
                first_file(message),
            ),
        }
    });
    let monogram = Monogram::of(message.as_ref().map_or(&server, |message| &message.author));
    MentionEntryView {
        server: slot.id,
        channel,
        monogram,
        photo,
        place,
        // The entries only have mentioned rooms: never empty.
        count: badge(activity.mentions()).unwrap_or_default(),
        message,
    }
}
