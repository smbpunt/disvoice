//! Everybody around a visitor, and all that they do (F602): in the open, in
//! voice, in the conversations of the visitor, and where the visitor is not.

#![allow(dead_code)]

use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, MessageId, PlaybackTarget, RoleRequest, SelfVoice,
    ServerMute, ServerRight, ShareAudio, ShareSource, SpeakingState, Status, UserId, VideoRequest,
};

use crate::avatar_common::{give, png};
use crate::common::Client;
use crate::common::roles::{MEMBER, grant, new_role, role_id};
use crate::common::settings::{Whom, allow, set_in};
use crate::direct_common::{self, direct_with, group_with, mark_read, typing};
use crate::files_common::Session;
use crate::members_common::ban;
use crate::play_common::{Bench, join, launch, leave, video};
use crate::profile_common::{rename, rename_self, set_status, set_tagline};
use crate::visitor_common::{
    Watched, as_member, close_the_list, does, mute, react, unreact, write,
};

/// « réservé » and « cave » are for the members; « jeu » and « repère » serve
/// the bench.
const PLACES: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"jeu\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"réservé\"\ntype = \"text\"\nview = [\"Membre\"]\n\
     [[channels]]\nname = \"cave\"\ntype = \"voice\"\nview = [\"Membre\"]\n\
     [[channels]]\nname = \"repère\"\ntype = \"voice\"\n";

/// In the names of those whom the visitor must never hear of.
pub const HIDDEN: &str = "caché";

const MODERATOR: u64 = MEMBER + 1;
const COLORED: u64 = MODERATOR + 1;

/// Everybody around the visitor.
pub struct Cast {
    pub bench: Bench,
    /// Writes in « général », Invisible.
    pub author: Session,
    /// Mentioned there, and reacts.
    pub cited: Session,
    /// In voice, away.
    pub voiced: Session,
    /// Write to the visitor, two by two and in a group.
    pub pal: Session,
    pub mate: Session,
    pub moderator: Session,
    /// Live everywhere that the visitor does not see.
    pub hidden: [Session; 2],
}

impl Cast {
    /// Everybody arrives; those who are hidden wrote in « général », before.
    pub async fn gather() -> (Self, Watched) {
        let mut bench = Bench::with_channels(PLACES).await;
        close_the_list(&mut bench.root).await;
        let mut requests = new_role(MODERATOR, &[ServerRight::ModerateMessages]);
        requests.extend(new_role(COLORED, &[]));
        for request in requests {
            does(&mut bench.root, request).await;
        }
        let mut hidden = [
            arrive(&mut bench, "caché-un").await,
            arrive(&mut bench, "caché-deux").await,
        ];
        let general = bench.channel("général");
        for one in &mut hidden {
            does(one, write(general, "d'avant")).await;
        }
        let client = Client::new();
        let session = Session::open(bench.server.local_addr(), &client, "visiteur").await;
        let visitor = Watched::new(session);
        let cast = Self {
            author: arrive(&mut bench, "auteur").await,
            cited: arrive(&mut bench, "cité").await,
            voiced: arrive(&mut bench, "vocal").await,
            pal: arrive(&mut bench, "ami").await,
            mate: arrive(&mut bench, "groupe").await,
            moderator: arrive(&mut bench, "modo").await,
            hidden,
            bench,
        };
        (cast, visitor)
    }

    /// What the author, the one they cite and the moderator do in the open.
    pub async fn write_in_general(&mut self) -> MessageId {
        let general = self.bench.channel("général");
        let server = self.bench.server.local_addr();
        set_status(&mut self.author, Status::Invisible)
            .await
            .0
            .unwrap();
        set_status(&mut self.cited, Status::Away).await.0.unwrap();
        give(&mut self.author, server, &png(2_000, 1)).await;
        let text = Some("bonjour @cité");
        let message = self.author.send(general, text, &[]).await.unwrap().id;
        self.author
            .edit(message, Some("salut @cité"), &[])
            .await
            .unwrap();
        does(&mut self.cited, react(message)).await;
        let moderator = self.moderator.user_id;
        does(&mut self.bench.root, grant(moderator, MODERATOR)).await;
        set_status(&mut self.moderator, Status::DoNotDisturb)
            .await
            .0
            .unwrap();
        set_tagline(&mut self.moderator, Some("veille"))
            .await
            .0
            .unwrap();
        let pin = ClientMessage::PinMessage {
            message_id: message,
        };
        does(&mut self.moderator, pin).await;
        for user in [self.author.user_id, self.cited.user_id] {
            does(&mut self.bench.root, grant(user, COLORED)).await;
        }
        rename_self(&mut self.author, "autrice").await.0.unwrap();
        give(&mut self.author, server, &png(2_500, 3)).await;
        message
    }

    /// Someone away joins the visitor in voice, shares, launches a video, is
    /// muted, and leaves.
    pub async fn talk(&mut self, visitor: &mut Watched) {
        let place = self.bench.channel("salon");
        set_status(&mut self.voiced, Status::Away).await.0.unwrap();
        join(&mut self.voiced, place).await.unwrap();
        visitor.listen().await;
        let to = ClientMessage::JoinVoice {
            channel_id: place,
            self_voice: SelfVoice::Open,
        };
        visitor.ask(to).await.unwrap();
        does(
            &mut self.voiced,
            ClientMessage::StartShare {
                source: ShareSource::Screen,
                audio: ShareAudio::Silent,
            },
        )
        .await;
        does(
            &mut self.voiced,
            ClientMessage::Video(VideoRequest::StartWebcam),
        )
        .await;
        let state = SpeakingState::Speaking;
        does(&mut self.voiced, ClientMessage::SetSpeaking { state }).await;
        set_status(&mut self.voiced, Status::DoNotDisturb)
            .await
            .0
            .unwrap();
        let launched = self.bench.launch(&mut self.voiced, "film").await;
        assert_eq!(launched, Ok(0));
        self.bench.noted(place).await;
        assert_eq!(self.bench.launch(&mut self.voiced, "suite").await, Ok(1));
        hush(&mut self.bench.root, &mut self.voiced, place).await;
        let voiced = self.voiced.user_id;
        for state in [ServerMute::Muted, ServerMute::Unmuted] {
            does(&mut self.bench.root, mute(voiced, state)).await;
        }
        visitor.listen().await;
        leave(&mut self.voiced).await;
        set_status(&mut self.voiced, Status::Online)
            .await
            .0
            .unwrap();
        visitor.ask(ClientMessage::LeaveVoice).await.unwrap();
    }

    /// The conversations of the visitor.
    pub async fn write_to(&mut self, visitor: &mut Watched) -> [ChannelId; 2] {
        set_status(&mut self.pal, Status::DoNotDisturb)
            .await
            .0
            .unwrap();
        let two = direct_with(&mut self.pal, visitor.id()).await;
        self.pal.send(two, Some("coucou"), &[]).await.unwrap();
        typing(&mut self.pal, two).await.unwrap();
        let both = [visitor.id(), self.pal.user_id];
        let group = group_with(&mut self.mate, &both).await;
        let last = self.mate.send(group, Some("encore"), &[]).await.unwrap().id;
        mark_read(&mut self.pal, group, last).await.unwrap();
        direct_common::rename(&mut self.mate, group, Some("trio"))
            .await
            .unwrap();
        direct_common::leave(&mut self.mate, group).await.unwrap();
        [two, group]
    }

    /// Everything that can happen to somebody, where the visitor is not.
    pub async fn live_unseen(&mut self) {
        let (reserved, cave) = (self.bench.channel("réservé"), self.bench.channel("cave"));
        let server = self.bench.server.local_addr();
        let [one, two] = &mut self.hidden;
        let (first, second) = (one.user_id, two.user_id);
        give(one, server, &png(3_000, 2)).await;
        let message = one
            .send(reserved, Some("@caché-deux ici"), &[])
            .await
            .unwrap();
        does(two, react(message.id)).await;
        does(two, unreact(message.id)).await;
        for status in [
            Status::Away,
            Status::Invisible,
            Status::Online,
            Status::DoNotDisturb,
        ] {
            set_status(one, status).await.0.unwrap();
        }
        set_tagline(one, Some("caché ici")).await.0.unwrap();
        join(one, cave).await.unwrap();
        join(two, cave).await.unwrap();
        let state = SpeakingState::Speaking;
        does(one, ClientMessage::SetSpeaking { state }).await;
        let target = PlaybackTarget::Video {
            video_id: self.bench.youtube.video("secret"),
        };
        let launched = launch(one, video(reserved, target)).await.0;
        assert_eq!(launched, Ok(0));
        self.bench.noted(cave).await;
        let root = &mut self.bench.root;
        for state in [ServerMute::Muted, ServerMute::Unmuted] {
            does(root, mute(first, state)).await;
        }
        hush(root, one, cave).await;
        leave(two).await;
        let place = direct_with(one, second).await;
        one.send(place, Some("entre nous"), &[]).await.unwrap();
        rename(root, first, "caché-trois").await.0.unwrap();
        does(root, grant(first, COLORED)).await;
        let role_id = role_id(COLORED);
        let revoke = RoleRequest::RevokeRole {
            user_id: first,
            role_id,
        };
        does(root, ClientMessage::Roles(revoke)).await;
        does(root, ClientMessage::Kick { user_id: first }).await;
        does(root, ban(first)).await;
    }

    pub fn id_of(&self, who: impl Fn(&Self) -> &Session) -> UserId {
        who(self).user_id
    }
}

/// `who` cuts their microphone, then only listens in this channel, and back.
async fn hush(admin: &mut Session, who: &mut Session, place: ChannelId) {
    for state in [SelfVoice::Muted, SelfVoice::Open] {
        does(who, ClientMessage::SetSelfVoice { state }).await;
    }
    for whom in [Whom::Admins, Whom::Everyone] {
        does(admin, set_in(place, allow(ChannelAction::Speak, whom))).await;
    }
}

/// A new member.
async fn arrive(bench: &mut Bench, nickname: &str) -> Session {
    let member = bench.member(nickname).await;
    does(&mut bench.root, as_member(member.user_id)).await;
    member
}
