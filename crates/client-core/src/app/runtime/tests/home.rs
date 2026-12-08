//! Accueil contre un vrai serveur (F151 à F153) : une mention `@tous` et
//! une mention personnelle comptées à part, lire un canal met l'accueil à
//! jour, « {n} en vocal ».

use super::admin::redeem;
use super::{Client, channel, server, shown};
use crate::app::intent::{Field, Intent};
use crate::app::view::{AppView, HomeCardView, HomeView, MainView, ReadingView};

fn home(view: &AppView) -> Option<&HomeView> {
    match &view.main {
        MainView::Home(home) => Some(home),
        MainView::Empty | MainView::Servers(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

fn card(view: &AppView) -> Option<&HomeCardView> {
    home(view)?.cards.first()
}

/// Alice écrit `body` dans le canal qu'elle affiche.
async fn post(alice: &mut Client, body: &str) {
    alice.send(Intent::Edit(Field::Composer, body.into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message envoyé", |view| {
            shown(view)
                .and_then(|server| server.chat.as_ref())
                .is_some_and(|chat| {
                    chat.composer.draft.text.is_empty()
                        && chat.messages.iter().any(|message| {
                            message
                                .segments
                                .iter()
                                .map(|s| s.text.as_str())
                                .collect::<String>()
                                == body
                        })
                })
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_counts_mentions_apart_and_follows_reading() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    // `@tous` est réservé aux admins (F114).
    redeem(&mut alice, &token.to_hex()).await;
    // Sur l'accueil, Bob ne lit rien.
    bob.send(Intent::OpenHome);
    bob.wait("accueil, tout est lu", |view| {
        home(view).is_some_and(|home| home.reading == ReadingView::AllRead && home.cards.is_empty())
    })
    .await;

    post(&mut alice, "@tous à table").await;
    post(&mut alice, "@bob tu viens ?").await;
    post(&mut alice, "sans mention").await;
    let view = bob
        .wait("trois non-lus, mentions à part", |view| {
            home(view).is_some_and(|home| {
                home.reading
                    == ReadingView::Figures {
                        active_servers: 1,
                        unread: 3,
                        everyone_mentions: 1,
                        personal_mentions: 1,
                    }
            })
        })
        .await;
    let first = card(&view).expect("carte du serveur");
    assert_eq!(first.name, "Chez nous");
    assert_eq!((first.personal_mentions, first.everyone_mentions), (1, 1));
    assert_eq!(first.in_voice, None);

    // La carte ouvre « accueil », seul canal non lu : il est lu, et
    // l'accueil le montre.
    bob.send(Intent::OpenHomeCard(first.server));
    bob.wait("accueil ouvert depuis la carte", |view| {
        channel(view, "accueil").is_some_and(|item| item.selected && item.unread.is_none())
    })
    .await;
    bob.send(Intent::OpenHome);
    bob.wait("tout est lu", |view| {
        home(view).is_some_and(|home| home.reading == ReadingView::AllRead && home.cards.is_empty())
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_card_tells_who_is_in_voice() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    bob.send(Intent::OpenHome);

    post(&mut alice, "on joue ?").await;
    bob.wait("carte sans vocal", |view| {
        card(view).is_some_and(|card| card.unread == 1 && card.in_voice.is_none())
    })
    .await;
    let view = alice.views.borrow().clone();
    alice.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    bob.wait("Alice en vocal", |view| {
        card(view).is_some_and(|card| card.in_voice.as_deref() == Some("1 en vocal"))
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
