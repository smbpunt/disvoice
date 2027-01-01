//! F602: all that a visitor is told while a whole server lives around them.
//! They know themselves, the staff, whom they read, whom they see in voice,
//! whom they write with and whom a channel cites, each no more than that; they
//! hear of nobody else, and of no number of members. What each message says is
//! written in `visitor_common::said`, where a new one must be classified.

mod avatar_common;
mod common;
mod direct_common;
mod files_common;
mod last_seen_common;
mod members_common;
mod play_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod visitor_cast;
mod visitor_common;
mod youtube_common;

use std::collections::BTreeSet;

use common::roles::set_role;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, DirectRequest, ErrorCode, MessageId, ProfileRequest, UserId,
};
use members_common::{ask_bans, ask_offline, unban};
use play_common::Bench;
use profile_common::nickname;
use visitor_cast::{Cast, HIDDEN};
use visitor_common::{
    Facet, Learnt, Watched, card, direct, does, kinds, reactors, reading, search_members,
};

/// The visitor asks for all that they can read, and for whom they cannot.
async fn ask_everything(
    visitor: &mut Watched,
    cast: &Cast,
    places: &[ChannelId],
    cited: MessageId,
) {
    for place in places {
        for request in reading(*place, "salut") {
            visitor.ask(request).await.unwrap();
        }
    }
    visitor.ask(reactors(cited)).await.unwrap();
    let list = DirectRequest::FetchConversations { before: None };
    visitor.ask(direct(list)).await.unwrap();
    visitor.ask(card(cast.moderator.user_id)).await.unwrap();
    let nobody = UserId::new(999_999).unwrap();
    for user in [
        nobody,
        cast.author.user_id,
        cast.pal.user_id,
        cast.hidden[0].user_id,
        cast.hidden[1].user_id,
    ] {
        assert_eq!(visitor.ask(card(user)).await, Err(ErrorCode::NotFound));
    }
    for request in [
        search_members("caché"),
        ask_offline(None, None),
        ask_bans(None, None),
    ] {
        assert_eq!(visitor.ask(request).await, Err(ErrorCode::Forbidden));
    }
    let old = nickname("visiteuse");
    let rename = ProfileRequest::SetNickname {
        user_id: cast.hidden[1].user_id,
        nickname: old,
    };
    let refused = visitor.ask(ClientMessage::Profile(rename)).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
}

fn of(learnt: &Learnt, user: UserId) -> Vec<Facet> {
    let facets = learnt.get(&user).cloned().unwrap_or_default();
    facets.into_iter().collect()
}

/// What the visitor was told all along, person by person.
#[tokio::test]
async fn a_visitor_hears_of_nobody_else_all_along() {
    use Facet::{Card, Gone, Id, Name, Picture, Roles, ShownRole, Status, There};
    let (mut cast, mut visitor) = Cast::gather().await;
    let message = cast.write_in_general().await;
    cast.talk(&mut visitor).await;
    let [two, group] = cast.write_to(&mut visitor).await;
    cast.live_unseen().await;
    visitor.listen().await;
    let general = cast.bench.channel("général");
    ask_everything(&mut visitor, &cast, &[general, two, group], message).await;
    let hidden = cast.hidden.each_ref().map(|one| one.user_id);
    let ids = (
        cast.id_of(|cast| &cast.author),
        cast.id_of(|cast| &cast.cited),
        cast.id_of(|cast| &cast.voiced),
    );
    let (pal, mate) = (cast.pal.user_id, cast.mate.user_id);
    let moderator = cast.moderator.user_id;
    // The staff changes, then everybody is cut, one after the other.
    for role in [Role::Admin, Role::Member] {
        does(&mut cast.bench.root, set_role(mate, role)).await;
    }
    let Cast {
        mut bench,
        author,
        cited,
        voiced,
        pal: gone,
        mate: leaving,
        moderator: last,
        hidden: others,
    } = cast;
    drop((author, cited, voiced, gone, leaving, last, others));
    visitor.listen().await;
    let learnt = visitor.learnt();
    let (author, cited, voiced) = ids;
    assert_eq!(of(&learnt, author), [Id, Name, Picture, ShownRole]);
    assert_eq!(of(&learnt, cited), [Id, Name]);
    assert_eq!(of(&learnt, voiced), [Id, Name, ShownRole, There, Gone]);
    assert_eq!(of(&learnt, pal), [Id, Name, ShownRole]);
    // An admin for a moment: known then, and gone at once after.
    let admin = [Id, Name, ShownRole, Roles, There, Gone];
    assert_eq!(of(&learnt, mate), admin);
    let staff = [Id, Name, Roles, There, Status, Gone, Card];
    assert_eq!(of(&learnt, moderator), staff);
    for user in hidden {
        assert_eq!(of(&learnt, user), [], "{user}");
    }
    let known = [author, cited, voiced, pal, mate, moderator];
    let known = known.into_iter().chain([visitor.id(), bench.root.user_id]);
    let known: BTreeSet<UserId> = known.collect();
    let heard: BTreeSet<UserId> = learnt.keys().copied().collect();
    assert_eq!(heard, known);
    assert!(!visitor.counts_members());
    for message in &visitor.told {
        let text = serde_json::to_string(message).unwrap();
        assert!(!text.contains(HIDDEN), "{text}");
    }
    covers(&visitor);
    unban_all(&mut bench).await;
    bench.server.shutdown().await;
}

/// The bans of the story are lifted in silence too.
async fn unban_all(bench: &mut Bench) {
    let bans = members_common::bans_page(&mut bench.root, None, None).await;
    for row in bans.unwrap().rows {
        does(&mut bench.root, unban(row.public_key)).await;
    }
}

/// The story went through all that says something of somebody.
fn covers(visitor: &Watched) {
    let heard = kinds(&visitor.told);
    for kind in [
        "view_refreshed",
        "user_connected",
        "user_disconnected",
        "status_changed",
        "profile_changed",
        "profile",
        "nickname_changed",
        "avatar_changed",
        "member_roles_changed",
        "voice_joined",
        "voice_left",
        "speaking_changed",
        "self_voice_changed",
        "speech_right_changed",
        "share_started",
        "share_stopped",
        "webcam_started",
        "webcam_stopped",
        "playback_changed",
        "playback_queue_changed",
        "message_created",
        "message_edited",
        "reaction_changed",
        "history",
        "pins",
        "search_results",
        "reactors",
        "conversation_opened",
        "conversation_updated",
        "conversations",
        "typing",
        "read_receipt",
        "server_mute_changed",
    ] {
        assert!(heard.contains(kind), "{kind} missing from {heard:?}");
    }
    assert!(!heard.contains("member_count_changed"));
    assert!(!heard.contains("members_changed"));
}
