//! F602, F584: for a visitor, nobody can tell whether a member is there, away,
//! invisible or gone. The same story is played on four servers, with the same
//! identities and the same clock: only the way the member is there differs. All
//! that the visitor receives is compared, in order: messages, answers, pages,
//! pictures.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;
mod visitor_common;

use avatar_common::{download, give, png, remove};
use common::roles::{MEMBER, grant};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    AvatarId, ClientMessage, DirectRequest, ErrorCode, ServerMessage, ServerMute, Status, UserId,
};
use files_common::Session;
use last_seen_common::World;
use members_common::{ask_bans, ask_offline, ban, heard, unban};
use profile_common::{join_voice, rename, set_status};
use role_common::revoke;
use visitor_common::{
    as_member, card, close_the_list, direct, mute, reading, search_members, write,
};

const PLACES: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\nhistory = \"full\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"cave\"\ntype = \"voice\"\nview = [\"Membre\"]\n";

/// How bob is there, once the visitor has seen him in voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Online,
    Away,
    Invisible,
    Gone,
}

/// What bob left that the visitor reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Nothing,
    AMessage,
}

/// One step, as the visitor lives it.
#[derive(Debug, PartialEq)]
struct Step {
    what: &'static str,
    answer: Option<Result<(), ErrorCode>>,
    /// In JSON, the picture of bob under one name on every server.
    told: Vec<String>,
    picture: u16,
}

/// The story on one server.
struct Story {
    world: World,
    visitor: Session,
    bob_client: Client,
    bob: UserId,
    session: Option<Session>,
    picture: AvatarId,
    steps: Vec<Step>,
}

async fn world(admin: Client) -> World {
    let config = config_with_admin(&admin, PLACES);
    let mut world = World::open_with(config, admin, tempfile::tempdir().unwrap()).await;
    close_the_list(&mut world.admin).await;
    world
}

impl Story {
    async fn open(way: Way, written: Written, clients: &[Client; 3]) -> Self {
        let [admin, bob_client, visitor] = clients.each_ref().map(Client::twin);
        let mut world = world(admin).await;
        let server = world.server.local_addr();
        let mut bob = world.enter(&bob_client, "bob", Status::DoNotDisturb).await;
        world.does(as_member(bob.user_id)).await;
        let picture = give(&mut bob, server, &png(2_000, 7)).await;
        if written == Written::AMessage {
            let general = bob.channel("général");
            bob.send(general, Some("bonjour"), &[]).await.unwrap();
        }
        let visitor = world.enter(&visitor, "visiteur", Status::Online).await;
        bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
        let mut story = Self {
            world,
            visitor,
            bob_client,
            bob: bob.user_id,
            session: None,
            picture,
            steps: Vec::new(),
        };
        story.note("arrival in voice").await;
        bob.ask(ClientMessage::LeaveVoice).await.0.unwrap();
        story.note("departure from voice").await;
        story.session = match way {
            Way::Gone => {
                drop(bob);
                None
            }
            Way::Online => Some(turned(bob, Status::Online).await),
            Way::Away => Some(turned(bob, Status::Away).await),
            Way::Invisible => Some(turned(bob, Status::Invisible).await),
        };
        story.note("departure").await;
        story
    }

    /// Notes what the visitor heard since the last step.
    async fn note(&mut self, what: &'static str) {
        self.step((what, None, Vec::new())).await;
    }

    async fn step(
        &mut self,
        (what, answer, mut told): (
            &'static str,
            Option<Result<(), ErrorCode>>,
            Vec<ServerMessage>,
        ),
    ) {
        told.extend(heard(&mut self.visitor).await);
        let server = self.world.server.local_addr();
        let token = Some(&self.visitor.token);
        let picture = download(server, token, &self.picture).await.status;
        let told = told.iter().map(|message| {
            let text = serde_json::to_string(message).unwrap();
            text.replace(self.picture.as_str(), "picture")
        });
        self.steps.push(Step {
            what,
            answer,
            told: told.collect(),
            picture,
        });
    }

    /// The visitor asks for this.
    async fn ask(&mut self, what: &'static str, request: ClientMessage) {
        let (answer, told) = self.visitor.ask(request).await;
        self.step((what, Some(answer), told)).await;
    }

    /// The admin does this, whatever they are answered.
    async fn admin(&mut self, what: &'static str, request: ClientMessage) {
        let _ = self.world.admin.ask(request).await;
        self.note(what).await;
    }

    /// Everything that the visitor can ask about bob.
    async fn question(&mut self) {
        let (user_id, general) = (self.bob, self.visitor.channel("général"));
        self.ask("card", card(user_id)).await;
        self.ask("search", search_members("bob")).await;
        self.ask("offline", ask_offline(None, None)).await;
        self.ask("bans", ask_bans(None, None)).await;
        self.ask("open", direct(DirectRequest::OpenDirect { user_id }))
            .await;
        self.ask("block", direct(DirectRequest::BlockUser { user_id }))
            .await;
        self.ask("unblock", direct(DirectRequest::UnblockUser { user_id }))
            .await;
        self.ask("kick", ClientMessage::Kick { user_id }).await;
        self.ask("mute", mute(user_id, ServerMute::Muted)).await;
        self.ask("mention", write(general, "où est @bob ?")).await;
        let [history, _, _] = reading(general, "bob");
        self.ask("history", history).await;
    }

    /// Everything that the admin can do to bob.
    async fn administer(&mut self) {
        let user_id = self.bob;
        rename(&mut self.world.admin, user_id, "robert")
            .await
            .0
            .unwrap();
        self.note("rename").await;
        self.admin("muted", mute(user_id, ServerMute::Muted)).await;
        self.admin("unmuted", mute(user_id, ServerMute::Unmuted))
            .await;
        self.admin("role taken", revoke(user_id, MEMBER)).await;
        self.admin("role given", grant(user_id, MEMBER)).await;
        remove(&mut self.world.admin, user_id).await.0.unwrap();
        self.note("picture removed").await;
        self.admin("kick", ClientMessage::Kick { user_id }).await;
        self.admin("ban", ban(user_id)).await;
        let key = self.bob_client.identity.public_key();
        self.admin("unban", unban(key)).await;
    }

    async fn play(way: Way, written: Written, clients: &[Client; 3]) -> Vec<Step> {
        let mut story = Self::open(way, written, clients).await;
        story.question().await;
        story.administer().await;
        story.world.stop().await;
        story.steps
    }
}

async fn turned(mut session: Session, status: Status) -> Session {
    set_status(&mut session, status).await.0.unwrap();
    session
}

/// The decisive test: whatever the way, the same steps, message for message.
#[tokio::test]
async fn a_visitor_cannot_tell_an_invisible_member_from_one_who_left() {
    let clients: [Client; 3] = std::array::from_fn(|_| Client::new());
    for written in [Written::Nothing, Written::AMessage] {
        let play = |way| Story::play(way, written, &clients);
        let (gone, invisible, online, away) = tokio::join!(
            play(Way::Gone),
            play(Way::Invisible),
            play(Way::Online),
            play(Way::Away),
        );
        let others = [
            (Way::Invisible, invisible),
            (Way::Online, online),
            (Way::Away, away),
        ];
        for (way, steps) in others {
            assert_eq!(steps.len(), gone.len());
            for (one, other) in gone.iter().zip(&steps) {
                assert_eq!(one, other, "{}: {way:?}, {written:?}", one.what);
            }
        }
        says_what_it_should(&gone, written);
    }
}

/// The story says something: bob seen in voice, and, if he wrote, his name, his
/// role and his picture; about the rest, like somebody who does not exist.
fn says_what_it_should(steps: &[Step], written: Written) {
    let step = |what| steps.iter().find(|step| step.what == what).unwrap();
    assert_eq!(step("arrival in voice").told.len(), 2);
    assert_eq!(step("departure from voice").told.len(), 2);
    assert_eq!(step("departure").told, [""; 0]);
    let unknown = Some(Err(ErrorCode::NotFound));
    let refused = Some(Err(ErrorCode::Forbidden));
    assert_eq!(step("card").answer, unknown);
    for what in ["search", "offline", "bans", "open", "kick", "mute"] {
        assert_eq!(step(what).answer, refused, "{what}");
    }
    let (told, picture, blocked) = match written {
        Written::Nothing => (0, 404, unknown),
        Written::AMessage => (1, 200, Some(Ok(()))),
    };
    assert_eq!(step("block").answer, blocked);
    for what in ["rename", "role taken", "role given", "picture removed"] {
        assert_eq!(step(what).told.len(), told, "{what}");
    }
    for what in ["muted", "unmuted", "kick", "ban", "unban"] {
        let last = steps.iter().rfind(|step| step.what == what).unwrap();
        assert_eq!(last.told, [""; 0], "{what}");
    }
    assert_eq!(step("card").picture, picture);
    assert_eq!(step("picture removed").picture, 404);
}
