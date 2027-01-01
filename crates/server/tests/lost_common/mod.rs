//! Tools for the tests of the rights lost (F607): a voice channel « perdu »
//! where alice does everything that a channel allows, each way to take one of
//! these rights from her, and what she still does.

#![allow(dead_code)]

use std::time::Duration;

use disvoice_protocol::{
    CategoryId, ChannelAction, ChannelId, ClientMessage, Emoji, ErrorCode, MessageId,
    PlaybackAction, PlaybackEntryId, PlaybackSpeed, Position, RoleRequest, ServerMessage,
    SettingsScope, ShareAudio, ShareSource, SpeakingState, UploadId, UserId, VideoRequest,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

use crate::access_common::{agreed, apply};
use crate::common::roles::{ADMIN, EVERYONE, MEMBER, grant, new_role, role_id};
use crate::common::settings::{Whom, allow, allow_roles, set, set_in};
use crate::files_common::{Session, bearer, file, put};
use crate::play_common::{Bench, control, join};
use crate::raw_common::tls;
use crate::role_common::{FIRST_CREATED, revoke, set_parent};

const PLACES: &str = "[[categories]]\nname = \"Salons\"\n\
     [[categories.channels]]\nname = \"perdu\"\ntype = \"voice\"\n\
     [[categories]]\nname = \"Fermés\"\n\
     [[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"jeu\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"repère\"\ntype = \"voice\"\n";

/// Bytes of the file being sent, half of them at first.
const HALF: usize = 50_000;

/// Longest wait for what must happen; reached only by a failure.
const PATIENCE: Duration = Duration::from_secs(20);

/// How a right of a channel is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    RoleRevoked,
    ParentChanged,
    RoleDeleted,
    ChannelList,
    CategoryList,
    ServerList,
    ChannelMoved,
    CategoryDeleted,
    ConfigFile,
}

/// What takes the right away.
enum Loss {
    Ask(ClientMessage),
    File(String, String),
}

/// Alice, in « perdu » with bob, an admin.
pub struct Scene {
    pub bench: Bench,
    pub alice: Session,
    pub bob: Session,
    pub place: ChannelId,
    action: ChannelAction,
    loss: Loss,
}

/// What alice did there before the loss.
pub struct Begun {
    pub own: MessageId,
    pub other: MessageId,
    /// Launched by bob, after hers.
    pub entry: PlaybackEntryId,
    pub upload: Sending,
}

fn category(bench: &Bench, name: &str) -> CategoryId {
    let mut all = bench.root.server.categories.iter();
    all.find(|category| category.name.as_str() == name)
        .unwrap()
        .id
}

/// A role without any right, held by alice.
fn holder(alice: UserId) -> Vec<ClientMessage> {
    let mut requests = new_role(FIRST_CREATED, &[]);
    requests.push(grant(alice, FIRST_CREATED));
    requests
}

fn moved(channel_id: ChannelId, category_id: CategoryId) -> ClientMessage {
    ClientMessage::MoveChannel {
        channel_id,
        category_id: Some(category_id),
        position: Position(0),
        confirmed: None,
    }
}

/// What gives `action` to alice by what the cause then takes away.
fn arrange(
    bench: &Bench,
    alice: UserId,
    (cause, action): (Cause, ChannelAction),
) -> (Vec<ClientMessage>, Loss) {
    let place = bench.channel("perdu");
    let (salons, closed) = (category(bench, "Salons"), category(bench, "Fermés"));
    let server = |whom| set(SettingsScope::Server, allow(action, whom));
    let under = |parent| set_parent(role_id(FIRST_CREATED), role_id(parent));
    let of = |category_id, whom| set(SettingsScope::Category { category_id }, allow(action, whom));
    match cause {
        Cause::RoleRevoked => (
            vec![grant(alice, MEMBER), server(Whom::Members)],
            Loss::Ask(revoke(alice, MEMBER)),
        ),
        Cause::ParentChanged => {
            let mut requests = holder(alice);
            requests.extend([under(MEMBER), server(Whom::Members)]);
            (requests, Loss::Ask(under(EVERYONE)))
        }
        Cause::RoleDeleted => {
            let mut requests = holder(alice);
            let named = allow_roles(action, &[FIRST_CREATED]);
            requests.push(set(SettingsScope::Server, named));
            let delete = RoleRequest::DeleteRole {
                role_id: role_id(FIRST_CREATED),
                confirmed: None,
            };
            (requests, Loss::Ask(ClientMessage::Roles(delete)))
        }
        Cause::ChannelList => (
            vec![set_in(place, allow(action, Whom::Everyone))],
            Loss::Ask(set_in(place, allow(action, Whom::Admins))),
        ),
        Cause::CategoryList => (
            vec![of(salons, Whom::Everyone)],
            Loss::Ask(of(salons, Whom::Admins)),
        ),
        Cause::ServerList => (
            vec![server(Whom::Everyone)],
            Loss::Ask(server(Whom::Admins)),
        ),
        Cause::ChannelMoved => {
            let given = vec![server(Whom::Everyone), of(closed, Whom::Admins)];
            (given, Loss::Ask(moved(place, closed)))
        }
        Cause::CategoryDeleted => {
            let delete = ClientMessage::DeleteCategory {
                category_id: salons,
                confirmed: None,
            };
            let given = vec![of(salons, Whom::Everyone), server(Whom::Admins)];
            (given, Loss::Ask(delete))
        }
        Cause::ConfigFile => {
            let line = |whom: Whom| format!("\n{} = {}", key(action), whom.in_file());
            let loss = Loss::File(line(Whom::Everyone), line(Whom::Admins));
            (vec![server(Whom::Everyone)], loss)
        }
    }
}

/// Name of the list of this action in the file.
fn key(action: ChannelAction) -> String {
    let value = serde_json::to_value(action).unwrap();
    value.as_str().unwrap().to_owned()
}

impl Scene {
    /// Alice may do everything in « perdu », `action` by what `cause` takes.
    pub async fn open(cause: Cause, action: ChannelAction) -> Self {
        let mut bench = Bench::with_channels(PLACES).await;
        let (place, general) = (bench.channel("perdu"), bench.channel("général"));
        let alice = bench.member("alice").await;
        let bob = bench.member("bob").await;
        agreed(&mut bench.root, grant(bob.user_id, ADMIN)).await;
        for action in ChannelAction::ALL {
            let open = allow(action, Whom::Everyone);
            if action.exists_in(disvoice_protocol::ChannelType::Text) {
                // « général » never changes: what she is told ends there.
                agreed(&mut bench.root, set_in(general, open.clone())).await;
            }
            agreed(&mut bench.root, set(SettingsScope::Server, open)).await;
        }
        let (requests, loss) = arrange(&bench, alice.user_id, (cause, action));
        for request in requests {
            agreed(&mut bench.root, request).await;
        }
        let mut scene = Self {
            bench,
            alice,
            bob,
            place,
            action,
            loss,
        };
        for session in [&mut scene.alice, &mut scene.bob] {
            join(session, place).await.unwrap();
        }
        scene
    }

    /// Alice uses each right; everything is going on when it returns.
    pub async fn begin(&mut self) -> Begun {
        let (place, alice, bob) = (self.place, &mut self.alice, &mut self.bob);
        let own = alice.send(place, Some("avant"), &[]).await.unwrap().id;
        let other = bob.send(place, Some("de bob"), &[]).await.unwrap().id;
        for request in [speaking(), share(), webcam()] {
            let answer = alice.ask(request.clone()).await.0;
            assert_eq!(answer, Ok(()), "{request:?}");
        }
        for title in ["un", "deux"] {
            self.bench.launch(alice, title).await.unwrap();
        }
        self.bench.launch(bob, "de bob").await.unwrap();
        let entry = self.bench.state(place).await.waiting[1].entry_id;
        let upload = Sending::begin(&self.bench, &mut self.alice, place).await;
        self.bench.told(&mut self.alice).await;
        self.bench.told(&mut self.bob).await;
        Begun {
            own,
            other,
            entry,
            upload,
        }
    }

    /// The right is lost: on return, the admin is answered.
    pub async fn lose(&mut self) {
        match &self.loss {
            Loss::Ask(request) => agreed(&mut self.bench.root, request.clone()).await,
            Loss::File(from, to) => apply(&mut self.bench.root, from, to).await,
        }
    }

    /// Is `action` still allowed, the one of the scene being lost?
    pub fn keeps(&self, action: ChannelAction) -> bool {
        let needs_writing = matches!(
            action,
            ChannelAction::SendFiles | ChannelAction::MentionEveryone
        );
        self.action != action
            && self.action != ChannelAction::View
            && !(needs_writing && self.action == ChannelAction::Write)
    }

    /// `granted`, or `refusal`, that of a channel that does not exist for what
    /// names it or its messages once it is not seen any more.
    pub fn expected(&self, action: ChannelAction, refusal: ErrorCode) -> Result<(), ErrorCode> {
        let hidden = self.action == ChannelAction::View;
        match self.keeps(action) {
            true => Ok(()),
            false if hidden => Err(ErrorCode::NotFound),
            false => Err(refusal),
        }
    }

    /// Changes the speed of what bob launched.
    pub async fn control(&mut self, entry: PlaybackEntryId) -> Result<(), ErrorCode> {
        let speed = PlaybackSpeed::ALL[0];
        control(&mut self.alice, entry, PlaybackAction::SetSpeed { speed }).await
    }

    pub async fn react(&mut self, message_id: MessageId) -> Result<(), ErrorCode> {
        let emoji = Emoji::new("👍").unwrap();
        let request = ClientMessage::AddReaction { message_id, emoji };
        self.alice.ask(request).await.0
    }
}

pub fn speaking() -> ClientMessage {
    let state = SpeakingState::Speaking;
    ClientMessage::SetSpeaking { state }
}

pub fn share() -> ClientMessage {
    ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    }
}

pub fn webcam() -> ClientMessage {
    ClientMessage::Video(VideoRequest::StartWebcam)
}

/// A file being sent, of which the server has received the first half.
pub struct Sending {
    pub id: UploadId,
    stream: TlsStream<TcpStream>,
}

impl Sending {
    pub async fn begin(bench: &Bench, session: &mut Session, place: ChannelId) -> Self {
        let size = 2 * HALF;
        let id = session.begin(place, file("a", size as u64)).await.unwrap();
        let mut stream = tls(bench.server.local_addr()).await;
        let head = format!(
            "PUT /uploads/{id} HTTP/1.1\r\nHost: t\r\n{}Content-Length: {size}\r\n\
             Connection: close\r\n\r\n",
            bearer(Some(&session.token))
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&[1; HALF]).await.unwrap();
        stream.flush().await.unwrap();
        // Another reception of the same file is refused once it goes on.
        let (server, path) = (bench.server.local_addr(), format!("/uploads/{id}"));
        while put(server, Some(&session.token), &path, &[1]).await.status != 409 {
            tokio::task::yield_now().await;
        }
        Self { id, stream }
    }

    /// Sends the rest; was the file taken? If not, the server closed without
    /// answering, or says that it is unknown.
    pub async fn finish(mut self) -> bool {
        // The server may have closed: its answer counts.
        let _ = self.stream.write_all(&[1; HALF]).await;
        let _ = self.stream.flush().await;
        let mut answer = Vec::new();
        let _ = self.stream.read_to_end(&mut answer).await;
        let taken = answer.starts_with(b"HTTP/1.1 204");
        let refused = answer.is_empty() || answer.starts_with(b"HTTP/1.1 404");
        assert!(taken || refused, "{}", String::from_utf8_lossy(&answer));
        taken
    }

    /// Waits for the server to close, nothing more being sent.
    pub async fn cut(mut self) {
        let mut answer = Vec::new();
        let reading = self.stream.read_to_end(&mut answer);
        let closed = tokio::time::timeout(PATIENCE, reading).await;
        assert!(closed.is_ok(), "the reception goes on");
        assert!(answer.is_empty(), "{}", String::from_utf8_lossy(&answer));
    }
}

/// What `user` is said to do by these messages, by its name in the protocol:
/// what ended first, and what they did since.
pub fn said_of(user: UserId, messages: &[ServerMessage]) -> Vec<String> {
    let of_user = |message: &&ServerMessage| {
        let json = serde_json::to_value(message).unwrap();
        let id = serde_json::to_value(user).unwrap();
        json["user_id"] == id || json["message"]["author_id"] == id
    };
    let told = messages.iter().filter(of_user);
    let name = |message| {
        let json = serde_json::to_value(message).unwrap();
        json["type"].as_str().unwrap().to_owned()
    };
    told.map(name).collect()
}
