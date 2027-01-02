//! The settings of the previews from a client (F398, F399): read and
//! changed by the admins only, heard by the admins after each change, the
//! state by everyone; disabled, no preview is loaded, sent nor served and
//! nothing is erased; the lists apply to the next loads only (S2), the
//! blocked one to every request of a load, never instead of F405.

mod common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use disvoice_protocol::{
    ChannelId, ClientMessage, DirectEvent, ErrorCode, FeatureState, History, HistoryAnchor,
    LinkPreviewEvent, LinkPreviewRequest, LinkPreviewSettings, MessageId, PreviewContent,
    ServerMessage,
};
use files_common::{Session, get};
use preview_common::{
    Previews, SITE_ADDRESS, is_preview_of, no_preview, page, page_with_image, picture_ids, png,
    preview_of, received, set_settings, settings,
};

const QUIET: Duration = Duration::from_millis(800);

fn settings_of(message: &ServerMessage) -> Option<&LinkPreviewSettings> {
    match message {
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(settings)) => {
            Some(settings)
        }
        _ => None,
    }
}

fn features_of(message: &ServerMessage) -> Option<FeatureState> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }) => {
            Some(features.link_previews)
        }
        _ => None,
    }
}

/// `get_link_preview_settings` by `session`: the settings that follow the
/// `ack`, or the refusal.
async fn get_settings(session: &mut Session) -> Result<LinkPreviewSettings, ErrorCode> {
    let request = ClientMessage::LinkPreview(LinkPreviewRequest::GetLinkPreviewSettings);
    session.ask(request).await.0?;
    let found = session.wait_for(|m| settings_of(m).is_some()).await;
    Ok(settings_of(&found)
        .cloned()
        .unwrap_or_else(|| unreachable!()))
}

async fn history_preview(session: &mut Session, channel: ChannelId, id: MessageId) -> bool {
    let request = ClientMessage::FetchHistory {
        channel_id: channel,
        anchor: HistoryAnchor::Latest,
    };
    session.ask(request).await.0.unwrap();
    let ServerMessage::History(History { messages, .. }) = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await
    else {
        unreachable!()
    };
    let found = messages.into_iter().find(|m| m.id == id).unwrap();
    found.link_preview.is_some()
}

/// F398, F399: the admins read and change the settings; a member is
/// refused both, and nothing changes. After a change, the admins hear the
/// settings, the members do not; everyone hears a change of the state, a
/// change of the lists alone announces no feature. The settings survive a
/// restart.
#[tokio::test]
async fn the_admins_manage_the_settings() {
    let previews = Previews::start("").await;
    let mut admin = previews.admin_session().await;
    let mut alice = previews.member("alice").await;
    let initial = get_settings(&mut admin).await.unwrap();
    assert_eq!(initial, settings(FeatureState::Enabled, &[], &[]));
    assert_eq!(get_settings(&mut alice).await, Err(ErrorCode::Forbidden));
    let wanted = settings(FeatureState::Disabled, &["good.example"], &["bad.example"]);
    let refused = set_settings(&mut alice, wanted.clone()).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    assert_eq!(get_settings(&mut admin).await.unwrap(), initial);
    let request = LinkPreviewRequest::SetLinkPreviewSettings(wanted.clone().into());
    let (answer, mut heard) = admin.ask(ClientMessage::LinkPreview(request)).await;
    answer.unwrap();
    heard.extend(received(&mut admin, QUIET).await);
    let told: Vec<_> = heard.iter().filter_map(settings_of).collect();
    assert_eq!(told, [&wanted]);
    let features: Vec<_> = heard.iter().filter_map(features_of).collect();
    assert_eq!(features, [FeatureState::Disabled]);
    let to_alice = received(&mut alice, QUIET).await;
    assert!(!to_alice.iter().any(|m| settings_of(m).is_some()));
    let features: Vec<_> = to_alice.iter().filter_map(features_of).collect();
    assert_eq!(features, [FeatureState::Disabled]);
    let lists_only = settings(FeatureState::Disabled, &[], &["bad.example"]);
    set_settings(&mut admin, lists_only.clone()).await.unwrap();
    let to_alice = received(&mut alice, QUIET).await;
    assert!(!to_alice.iter().any(|m| features_of(m).is_some()));
    let late = previews.member("late").await;
    assert_eq!(late.server.features.link_previews, FeatureState::Disabled);
    let previews = previews.restart().await;
    let mut admin = previews.admin_session().await;
    assert_eq!(get_settings(&mut admin).await.unwrap(), lists_only);
    previews.server.shutdown().await;
}

/// F398: a domain that is not in the form the server keeps is refused
/// (`malformed_message`, the client shows « Domaine invalide. »), and
/// nothing changes.
#[tokio::test]
async fn an_invalid_domain_is_refused() {
    let previews = Previews::start("").await;
    let mut admin = previews.admin_session().await;
    let wanted = settings(FeatureState::Disabled, &["xn--a.example"], &[]);
    let refused = set_settings(&mut admin, wanted).await;
    assert_eq!(refused, Err(ErrorCode::MalformedMessage));
    let kept = get_settings(&mut admin).await.unwrap();
    assert_eq!(kept, settings(FeatureState::Enabled, &[], &[]));
    previews.server.shutdown().await;
}

/// F399, S1: disabled, no preview is loaded nor sent, the existing ones
/// leave the messages and their pictures answer `404`; nothing is erased:
/// enabled again, they come back.
#[tokio::test]
async fn disabling_hides_everything_and_erases_nothing() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/a",
        Route::page("text/html", page_with_image("A", "/image.png")),
    );
    site.route("/b", Route::page("text/html", page("B", "")));
    site.route("/image.png", Route::page("image/png", png()));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let shown = alice
        .send(general, Some("http://news.example/a"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, shown.id).await;
    let picture = picture_ids(&preview).remove(0);
    previews.set(FeatureState::Disabled, &[], &[]).await;
    let asked = previews.requests();
    let later = alice
        .send(general, Some("http://news.example/b"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.requests(), asked, "nothing loaded");
    assert!(!history_preview(&mut alice, general, shown.id).await);
    let path = format!("/previews/{picture}");
    let address = previews.server.local_addr();
    assert_eq!(get(address, Some(&alice.token), &path).await.status, 404);
    previews.set(FeatureState::Enabled, &[], &[]).await;
    assert!(history_preview(&mut alice, general, shown.id).await);
    assert!(!history_preview(&mut alice, general, later.id).await);
    assert_eq!(get(address, Some(&alice.token), &path).await.status, 200);
    previews.server.shutdown().await;
}

/// F398, S2, S3: a non-empty allowed list keeps the other sites and the
/// links written with an address out; a domain covers its subdomains; a
/// list changed applies to the next loads only.
#[tokio::test]
async fn the_allowed_list_keeps_the_other_sites_out() {
    let previews = Previews::start("").await;
    previews.site("news.example").site("www.good.example");
    let site = &previews.world.site;
    site.route("/a", Route::page("text/html", page("A", "")));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let before = alice
        .send(general, Some("http://news.example/a"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, before.id).await;
    previews
        .set(FeatureState::Enabled, &["good.example"], &[])
        .await;
    let asked = previews.requests();
    let address = format!("http://{SITE_ADDRESS}/a");
    for link in ["http://news.example/a?x", address.as_str()] {
        alice.send(general, Some(link), &[]).await.unwrap();
    }
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.requests(), asked, "not contacted");
    let allowed = alice
        .send(general, Some("http://www.good.example/a"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, allowed.id).await;
    assert!(history_preview(&mut alice, general, before.id).await, "S2");
    previews.server.shutdown().await;
}

/// F398: the blocked list applies to the link, to a redirect and to the
/// thumbnail, subdomains and a final dot included.
#[tokio::test]
async fn the_blocked_list_applies_to_every_request() {
    let previews = Previews::start("").await;
    previews
        .site("news.example")
        .site("evil.example")
        .site("www.evil.example")
        .site("cdn.evil.example");
    let site = &previews.world.site;
    site.route(
        "/card",
        Route::page(
            "text/html",
            page_with_image("Carte", "http://cdn.evil.example/image.png"),
        ),
    );
    site.route("/go", Route::redirect("http://evil.example./landing"));
    site.route("/landing", Route::page("text/html", page("Arrivée", "")));
    site.route("/image.png", Route::page("image/png", png()));
    previews
        .set(FeatureState::Enabled, &[], &["evil.example"])
        .await;
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let card = alice
        .send(general, Some("http://news.example/card"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, card.id).await;
    let PreviewContent::Page { thumbnail, .. } = preview.content() else {
        panic!("a page");
    };
    assert_eq!(*thumbnail, None);
    let redirected = alice
        .send(general, Some("http://news.example/go"), &[])
        .await
        .unwrap();
    let direct = alice
        .send(general, Some("http://www.evil.example/landing"), &[])
        .await
        .unwrap();
    let later = received(&mut alice, QUIET).await;
    for id in [redirected.id, direct.id] {
        assert!(!later.iter().any(|m| is_preview_of(m, id)));
    }
    let paths = previews.paths();
    assert!(!paths.iter().any(|p| p == "/landing" || p == "/image.png"));
    previews.server.shutdown().await;
}

/// F398, F405: an address refused stays refused whatever the lists: an
/// allowed domain on a private address is never contacted.
#[tokio::test]
async fn the_lists_never_open_a_refused_address() {
    let previews = Previews::start("").await;
    previews.host_at("inside.example", "10.1.2.3");
    previews
        .set(FeatureState::Enabled, &["inside.example"], &[])
        .await;
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    alice
        .send(general, Some("http://inside.example/page"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.world.net.connections_to("10.1.2.3"), 0);
    previews.server.shutdown().await;
}
