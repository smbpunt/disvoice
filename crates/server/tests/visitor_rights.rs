//! F602: what a visitor knows of the others follows at once, without connecting
//! again, when their own rights change, when someone joins or leaves the staff,
//! and when a session is cut short. Against a real server.

mod avatar_common;
mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;
mod visitor_common;

use avatar_common::{download, give, png};
use common::roles::{MEMBER, grant, set_role};
use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, ProfileEvent, SelfVoice, ServerMessage, ServerRight,
    Status, UserId,
};
use files_common::Session;
use last_seen_common::World;
use members_common::{ban, bans_page, offline_page};
use profile_common::{disconnected, is_connected, nickname, rename, set_status};
use role_common::revoke;
use visitor_common::{Watched, as_member, card, close_the_list, does, learnt, write};

const PLACES: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"cave\"\ntype = \"voice\"\nview = [\"Membre\"]\n";

async fn world() -> World {
    let admin = Client::new();
    let config = config_with_admin(&admin, PLACES);
    let mut world = World::open_with(config, admin, tempfile::tempdir().unwrap()).await;
    close_the_list(&mut world.admin).await;
    world
}

/// The right to see the members, gained then lost by someone who stays there:
/// everybody is given, then taken back, without connecting again.
#[tokio::test]
async fn the_members_are_given_then_taken_back_live() {
    let mut world = world().await;
    let alice = world.enter(&Client::new(), "alice", Status::Away).await;
    let hidden = Client::new();
    let hidden = world.enter(&hidden, "fantôme", Status::Invisible).await;
    let visitor = world
        .enter(&Client::new(), "visiteur", Status::Online)
        .await;
    let mut visitor = Watched::new(visitor);
    assert_eq!(visitor.session.server.member_count, None);
    let admin = world.admin.user_id;
    let listed = |message: &ServerMessage| match message {
        ServerMessage::ViewRefreshed { server } => {
            let users = server.users.iter().map(|user| user.user_id);
            Some((users.collect::<Vec<_>>(), server.member_count.is_some()))
        }
        _ => None,
    };
    assert_eq!(
        listed(&visitor.told[0]),
        Some((vec![admin, visitor.id()], false))
    );

    world.does(as_member(visitor.id())).await;
    let told = visitor.listen().await;
    let states: Vec<_> = told.iter().filter_map(listed).collect();
    let everybody = vec![admin, alice.user_id, visitor.id()];
    assert_eq!(states, [(everybody, true)]);
    assert!(!learnt(&told).contains_key(&hidden.user_id));
    let (mut alice, mut hidden) = (alice, hidden);
    set_status(&mut alice, Status::Online).await.0.unwrap();
    set_status(&mut hidden, Status::Online).await.0.unwrap();
    let told = visitor.listen().await;
    let back = |m: &ServerMessage| is_connected(m, hidden.user_id, Status::Online);
    assert!(told.iter().any(back));
    visitor.ask(card(alice.user_id)).await.unwrap();

    world.does(revoke(visitor.id(), MEMBER)).await;
    let told = visitor.listen().await;
    let states: Vec<_> = told.iter().filter_map(listed).collect();
    assert_eq!(states, [(vec![admin, visitor.id()], false)]);
    visitor.told.clear();
    set_status(&mut alice, Status::Away).await.0.unwrap();
    rename(&mut world.admin, alice.user_id, "alicia")
        .await
        .0
        .unwrap();
    drop((alice, hidden));
    assert_eq!(visitor.listen().await, []);
    world.stop().await;
}

/// A moderator named is shown at once, then no longer, and their session cut
/// right after says nothing; the same for an admin.
#[tokio::test]
async fn a_moderator_named_is_shown_and_a_former_one_is_forgotten() {
    let mut world = world().await;
    let mut alice = world.enter(&Client::new(), "alice", Status::Away).await;
    let visitor = world
        .enter(&Client::new(), "visiteur", Status::Online)
        .await;
    let mut visitor = Watched::new(visitor);
    let id = alice.user_id;
    for request in common::roles::new_role(MEMBER + 1, &[ServerRight::ModerateVoice]) {
        world.does(request).await;
    }
    visitor.listen().await;
    let moderator = [grant(id, MEMBER + 1), revoke(id, MEMBER + 1)];
    let admin = [Role::Admin, Role::Member].map(|role| set_role(id, role));
    for [named, removed] in [moderator, admin] {
        world.does(named).await;
        let told = visitor.listen().await;
        assert!(is_connected(&told[0], id, Status::Away), "{told:?}");
        let (set, _) = set_status(&mut alice, Status::DoNotDisturb).await;
        set.unwrap();
        set_status(&mut alice, Status::Away).await.0.unwrap();
        assert_eq!(visitor.listen().await.len(), 2);
        visitor.ask(card(id)).await.unwrap();
        world.does(removed).await;
        visitor.told.clear();
        visitor.listen().await;
        let gone = visitor.told.iter().filter(|m| **m == disconnected(id));
        assert_eq!(gone.count(), 1);
        assert_eq!(visitor.ask(card(id)).await, Err(ErrorCode::NotFound));
    }
    drop(alice);
    assert_eq!(visitor.listen().await, []);
    world.stop().await;
}

/// A new nickname, seen by those who know its owner.
fn renamed(user_id: UserId, text: &str) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::NicknameChanged {
        user_id,
        nickname: nickname(text),
    })
}

/// X204: whoever gives roles or manages the members without seeing them lists the
/// staff alone, counts nobody else, and acts on those they see; a stranger
/// answers like nobody, connected, away or invisible. The bans stay whole.
#[tokio::test]
async fn whoever_lists_without_seeing_reads_the_staff_alone() {
    let mut world = world().await;
    let (giver, modo) = (MEMBER + 1, MEMBER + 2);
    let rights = [ServerRight::GiveRoles, ServerRight::ManageMembers];
    let lister = world.holder(giver, &rights).await;
    let moderator = world.holder(modo, &[ServerRight::ModerateVoice]).await;
    let moderator_id = moderator.user_id;
    world.close(moderator).await;
    let mut lister = Watched::new(lister);
    let mut strangers = Vec::new();
    for (name, status) in [("un", Status::Online), ("deux", Status::Invisible)] {
        let session = world.enter(&Client::new(), name, status).await;
        strangers.push(session);
    }
    let gone = world.enter(&Client::new(), "trois", Status::Online).await;
    let gone_id = gone.user_id;
    world.close(gone).await;
    lister.listen().await;

    let page = offline_page(&mut lister.session, None, None).await.unwrap();
    let listed: Vec<UserId> = page.rows.iter().map(|row| row.user_id).collect();
    assert_eq!((listed, page.total), (vec![moderator_id], 1));
    let found = offline_page(&mut lister.session, Some("trois"), None).await;
    assert_eq!(found.unwrap().total, 0);

    let strangers = strangers.iter().map(|session| session.user_id);
    for user_id in strangers.chain([gone_id, UserId::new(999_999).unwrap()]) {
        for request in [
            grant(user_id, giver),
            ClientMessage::Kick { user_id },
            ban(user_id),
        ] {
            let refused = lister.ask(request.clone()).await;
            assert_eq!(refused, Err(ErrorCode::NotFound), "{request:?}");
        }
    }
    assert_eq!(lister.listen().await, []);
    world.does(ban(gone_id)).await;
    assert_eq!(members_common::changes(&lister.listen().await), 1);
    let bans = bans_page(&mut lister.session, None, None).await.unwrap();
    assert_eq!(bans.total, 1);
    world.stop().await;
}

/// F303: whoever holds the identifier of a picture only reads that of somebody
/// they know; that of a stranger answers like one that never was, whether its
/// owner is here or Invisible. Their first message gives it.
#[tokio::test]
async fn the_picture_of_a_stranger_is_not_served() {
    let world = world().await;
    let address = world.server.local_addr();
    let visitor = world
        .enter(&Client::new(), "visiteur", Status::Online)
        .await;
    for (name, status) in [("ici", Status::Online), ("caché", Status::Invisible)] {
        let mut owner = world.enter(&Client::new(), name, status).await;
        let picture = give(&mut owner, address, &png(100, 1)).await;
        let served = download(address, Some(&owner.token), &picture).await;
        assert_eq!(served.status, 200, "one's own");
        let served = download(address, Some(&visitor.token), &picture).await;
        let replaced = give(&mut owner, address, &png(100, 2)).await;
        let never = download(address, Some(&visitor.token), &picture).await;
        assert_eq!((served.status, never.status), (404, 404), "{name}");
        assert_eq!(served.body, never.body);
        let general = owner.channel("général");
        does(&mut owner, write(general, "salut")).await;
        let served = download(address, Some(&visitor.token), &replaced).await;
        assert_eq!(served.status, 200, "{name} is read");
        world.close_hidden(owner).await;
    }
    world.stop().await;
}

/// Someone cut in the middle of a voice channel is gone for a visitor who sees
/// it, and nothing happened in one that they do not see.
#[tokio::test]
async fn a_session_cut_in_voice_is_told_to_those_who_see_the_channel() {
    let mut world = world().await;
    let visitor = world
        .enter(&Client::new(), "visiteur", Status::Online)
        .await;
    let mut visitor = Watched::new(visitor);
    for (place, seen) in [("salon", true), ("cave", false)] {
        let mut alice = world.enter(&Client::new(), place, Status::Away).await;
        let id = alice.user_id;
        world.does(as_member(id)).await;
        let channel_id = world.admin.channel(place);
        play_join(&mut alice, channel_id).await;
        let told = visitor.listen().await;
        assert_eq!(learnt(&told).contains_key(&id), seen, "{told:?}");
        rename(&mut world.admin, id, "autre").await.0.unwrap();
        let expected = if seen {
            vec![renamed(id, "autre")]
        } else {
            Vec::new()
        };
        assert_eq!(visitor.listen().await, expected);
        drop(alice);
        let told = visitor.listen().await;
        assert_eq!(told.contains(&disconnected(id)), seen, "{told:?}");
        assert_eq!(learnt(&told).contains_key(&id), seen);
        rename(&mut world.admin, id, place).await.0.unwrap();
        assert_eq!(visitor.listen().await, []);
    }
    world.stop().await;
}

async fn play_join(session: &mut Session, channel_id: ChannelId) {
    let join = ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    };
    session.ask(join).await.0.unwrap();
}
