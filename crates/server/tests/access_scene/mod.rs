//! Someone who lost a channel read « since arrival », then found it again as an
//! admin, and what was said there before and after (F608).

use disvoice_protocol::{
    ChannelAction, ChannelId, ChatMessage, ClientMessage, ErrorCode, FileId, MessageId,
    ServerMessage,
};

use crate::common::Client;
use crate::common::fake_site::Route;
use crate::common::roles::{ADMIN, grant};
use crate::common::settings::{Whom, allow, set_in};
use crate::files_common::{Session, image, put};
use crate::preview_common::{Previews, page_with_image, picture_ids, png, preview_of};
use crate::reaction_common::react;
use crate::storage_common::pin;

const VOICE: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"";
const LINK: &str = "ancien http://news.example/article";

/// What was said before the access was found again, and after.
pub struct Scene {
    pub previews: Previews,
    /// Admin all along.
    pub root: Session,
    /// Lost the access, then is an admin.
    pub bob: Session,
    pub bob_client: Client,
    pub place: ChannelId,
    /// Of bob.
    pub own: MessageId,
    /// Of root, with a link and its preview, pinned, reacted to.
    pub linked: MessageId,
    pub picture: String,
    /// Of root, with a file.
    pub filed: MessageId,
    pub file: FileId,
    /// Of root, pinned and reacted to, after the return.
    pub fresh: MessageId,
}

pub async fn done(session: &mut Session, request: ClientMessage) {
    let answer = session.ask(request.clone()).await.0;
    assert_eq!(answer, Ok(()), "{request:?}");
}

/// An image and its thumbnail, sent by `session`.
async fn post_image(session: &mut Session, previews: &Previews, place: ChannelId) -> ChatMessage {
    let server = previews.server.local_addr();
    let upload = session.begin(place, image("ancien.png", 6, 3)).await;
    let upload = upload.unwrap();
    for (part, bytes) in [("", b"pixels".as_slice()), ("/thumbnail", b"min")] {
        let path = format!("/uploads/{upload}{part}");
        let sent = put(server, Some(&session.token), &path, bytes).await;
        assert_eq!(sent.status, 204);
    }
    session.send(place, None, &[upload]).await.unwrap()
}

impl Scene {
    pub async fn new() -> Self {
        let previews = Previews::start(VOICE).await;
        previews.site("news.example");
        let site = &previews.world.site;
        let page = page_with_image("Article", "/image.png");
        for path in ["/article", "/suivant"] {
            site.route(path, Route::page("text/html", page.clone()));
        }
        site.route("/image.png", Route::page("image/png", png()));
        let mut root = previews.admin_session().await;
        let bob_client = Client::new();
        let server = previews.server.local_addr();
        let mut bob = Session::open(server, &bob_client, "bob").await;
        let place = root.channel("général");
        let own = bob.send(place, Some("ancien de bob"), &[]).await;
        let own = own.unwrap().id;
        let linked = root.send(place, Some(LINK), &[]).await.unwrap().id;
        let picture = picture_ids(&preview_of(&mut root, linked).await).remove(0);
        let filed = post_image(&mut root, &previews, place).await;
        for id in [own, linked] {
            pin(&mut root, id).await;
            done(&mut root, react(id, "👍")).await;
        }
        root.agree_if_asked(set_in(place, allow(ChannelAction::View, Whom::Admins)))
            .await;
        done(&mut root, grant(bob.user_id, ADMIN)).await;
        let fresh = root.send(place, Some("ancien ? nouveau"), &[]).await;
        let fresh = fresh.unwrap().id;
        pin(&mut root, fresh).await;
        done(&mut root, react(fresh, "👍")).await;
        // All that precedes is answered: nothing else is to come.
        let is_change = |m: &ServerMessage| matches!(m, ServerMessage::ReactionChanged { message_id, .. } if *message_id == fresh);
        bob.wait_for(is_change).await;
        Self {
            previews,
            root,
            bob,
            bob_client,
            place,
            own,
            linked,
            picture,
            file: filed.content.attachments()[0].id,
            filed: filed.id,
            fresh,
        }
    }

    pub fn old(&self) -> [MessageId; 3] {
        [self.own, self.linked, self.filed]
    }

    pub async fn stop(self) {
        self.previews.server.shutdown().await;
    }
}

impl Session {
    async fn agree_if_asked(&mut self, request: ClientMessage) {
        match self.ask(request.clone()).await.0 {
            Ok(()) => {}
            Err(ErrorCode::ConfirmationRequired { .. }) => {
                self.agree(request).await;
            }
            Err(error) => panic!("{request:?}: {error:?}"),
        }
    }

    /// Asks, then the first answer that `wanted` recognizes, wherever it comes
    /// around the `ack`.
    pub async fn page(
        &mut self,
        request: ClientMessage,
        wanted: impl Fn(&ServerMessage) -> bool,
    ) -> ServerMessage {
        let (answer, before) = self.ask(request).await;
        assert_eq!(answer, Ok(()));
        match before.into_iter().find(&wanted) {
            Some(page) => page,
            None => self.wait_for(wanted).await,
        }
    }
}
