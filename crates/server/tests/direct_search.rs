//! `search_members` (T124, F321), against a real server: the rule of F221
//! or the start of the nickname, offline members included, an invisible
//! member found like an offline one, neither oneself nor the banned, 25 at
//! most, and what each can do with them.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, ban, nicknames, search, set_policy};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    DirectAvailability, DirectPolicy, MEMBER_SEARCH_SIZE, MemberMatch, Status, UserId,
};
use files_common::Session;
use storage_common::start_server;

/// Nicknames found, sorted, to compare without depending on the order.
fn sorted(found: &[MemberMatch]) -> Vec<String> {
    let mut names = nicknames(found);
    names.sort();
    names
}

/// The match of `user` among `found`.
fn match_of(found: &[MemberMatch], user: UserId) -> &MemberMatch {
    found.iter().find(|m| m.user_id == user).unwrap()
}

/// F221, F321: a query without a word of two characters searches the start
/// of the nickname, otherwise the words by their start; offline and
/// invisible members are found, neither the requester nor the banned; a
/// refusing member is said `refused`.
#[tokio::test]
async fn a_search_follows_the_rule_of_f221() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut emma = Session::open(address, &Client::new(), "Emma").await;
    let mut eliane = Session::open(address, &Client::new(), "Éliane").await;
    let offline = Session::open(address, &Client::new(), "Elvis")
        .await
        .user_id;
    let hidden = Session::open_as(address, &Client::new(), "Ella", Status::Invisible).await;
    let marc = Session::open(address, &Client::new(), "Marc Dupont").await;
    let banned = Session::open(address, &Client::new(), "Elsa").await;
    ban(&mut root, banned.user_id).await;
    assert_eq!(set_policy(&mut eliane, DirectPolicy::Nobody).await, Ok(()));
    let found = search(&mut emma, "e").await.unwrap();
    assert_eq!(sorted(&found), ["Ella", "Elvis", "Éliane"]);
    assert_eq!(
        match_of(&found, eliane.user_id).direct,
        DirectAvailability::Refused
    );
    assert_eq!(
        match_of(&found, offline).direct,
        DirectAvailability::Available
    );
    assert_eq!(
        match_of(&found, hidden.user_id).direct,
        DirectAvailability::Available
    );
    let words = search(&mut emma, "dup").await.unwrap();
    assert_eq!(nicknames(&words), ["Marc Dupont"]);
    assert_eq!(words[0].user_id, marc.user_id);
    assert!(search(&mut emma, "upon").await.unwrap().is_empty());
    let accents = search(&mut emma, "eli").await.unwrap();
    assert_eq!(nicknames(&accents), ["Éliane"]);
    let by_admin = search(&mut root, "éli").await.unwrap();
    assert_eq!(by_admin[0].direct, DirectAvailability::Available);
    assert!(search(&mut emma, "emma").await.unwrap().is_empty());
    assert!(search(&mut emma, "elsa").await.unwrap().is_empty());
    server.shutdown().await;
}

/// F321: 25 members at most.
#[tokio::test]
async fn a_search_gives_25_members_at_most() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut me = Session::open(address, &Client::new(), "moi").await;
    for index in 0..MEMBER_SEARCH_SIZE + 3 {
        Session::open(address, &Client::new(), &format!("test{index:02}")).await;
    }
    let found = search(&mut me, "test").await.unwrap();
    assert_eq!(found.len(), MEMBER_SEARCH_SIZE);
    server.shutdown().await;
}
