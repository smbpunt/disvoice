//! Accueil contre un vrai serveur (F151 à F153, F168 à F171) : mentions
//! comptées à part, une mention reçue en direct apparaît avec son texte et
//! disparaît quand le salon est lu, salons en direct, « Rejoindre ».

use super::admin::redeem;
use super::{Client, RunningServer, channel, server, shown};
use crate::app::intent::{Field, Intent};
use crate::app::view::{AppView, BusyHomeView, CalmHomeView, HomePage, MainView};

fn busy(view: &AppView) -> Option<&BusyHomeView> {
    match &view.main {
        MainView::Home(home) => match &home.page {
            HomePage::Busy(busy) => Some(busy),
            HomePage::Calm(_) => None,
        },
        MainView::Empty | MainView::Servers(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

fn calm(view: &AppView) -> Option<&CalmHomeView> {
    match &view.main {
        MainView::Home(home) => match &home.page {
            HomePage::Calm(calm) => Some(calm),
            HomePage::Busy(_) => None,
        },
        MainView::Empty | MainView::Servers(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

/// Un serveur, Alice et Bob dessus ; Bob regarde l'accueil.
async fn alice_and_bob(data: &std::path::Path) -> (RunningServer, Client, Client) {
    let server = server(data).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    bob.send(Intent::OpenHome);
    (server, alice, bob)
}

/// Bob voit l'accueil calme, tout lu.
async fn all_read(bob: &mut Client, what: &str) {
    bob.wait(what, |view| {
        calm(view).is_some_and(|calm| calm.reading == "Tout est lu.")
    })
    .await;
}

/// Arrête les deux clients puis le serveur.
async fn stop(alice: Client, bob: Client, server: RunningServer) {
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Alice écrit `body` dans le canal qu'elle affiche.
async fn post(alice: &mut Client, body: &str) {
    alice.send(Intent::Edit(Field::Composer, body.into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message envoyé", |view| {
            shown(view)
                .and_then(|server| server.chat())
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

/// F168, F170 : la mention arrive pendant que Bob regarde l'accueil, avec
/// son texte ; le salon ouvert depuis l'entrée est lu, et l'accueil
/// redevient calme.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_live_mention_appears_then_goes_once_read() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let (server, mut alice, mut bob) = alice_and_bob(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    // `@tous` est réservé aux admins (F114).
    redeem(&mut alice, &token.to_hex()).await;
    all_read(&mut bob, "accueil calme, tout est lu").await;

    post(&mut alice, "@tous à table").await;
    post(&mut alice, "@bob tu viens ?").await;
    post(&mut alice, "sans mention").await;
    let view = bob
        .wait("trois non-lus, mentions à part", |view| {
            busy(view).is_some_and(|busy| {
                let values: Vec<u64> = busy.figures.iter().map(|figure| figure.value).collect();
                values == [3, 1, 1, 1, 0]
            })
        })
        .await;
    let page = busy(&view).expect("accueil ordinaire");
    assert_eq!(page.title, "Bon retour, bob.");
    assert_eq!(page.cards[0].name, "Chez nous");
    assert_eq!(page.cards[0].mentions.as_deref(), Some("2"));
    let entry = &page.mentions[0];
    assert_eq!(entry.place, "Chez nous · #accueil");
    assert_eq!(entry.count, "2");
    let message = entry.message.as_ref().expect("mention reçue en direct");
    assert_eq!(
        (message.author.as_str(), message.text.as_str()),
        ("alice", "@bob tu viens ?")
    );

    bob.send(Intent::OpenHomeChannel(entry.server, entry.channel));
    bob.wait("salon ouvert et lu", |view| {
        channel(view, "accueil").is_some_and(|item| item.selected && item.unread.is_none())
    })
    .await;
    bob.send(Intent::OpenHome);
    all_read(&mut bob, "plus de mention, accueil calme").await;

    stop(alice, bob, server).await;
}

/// F169, F171 : Alice en vocal se voit sur la carte « En direct » de
/// l'accueil calme, puis sur la carte du serveur ; « Rejoindre » y fait
/// entrer Bob.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn join_from_home_joins_the_room() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let (server, mut alice, mut bob) = alice_and_bob(data.path()).await;
    let view = alice.views.borrow().clone();
    let salon = channel(&view, "salon").expect("salon").id;
    alice.send(Intent::JoinVoice(salon));
    // Alice écrit dans le chat du salon vocal, ouvert depuis la vue
    // d'appel (F184).
    alice.send(Intent::SelectChannel(salon));
    bob.wait("Alice en direct", |view| {
        calm(view).is_some_and(|calm| {
            calm.talking == "Un salon parle en ce moment."
                && calm
                    .live
                    .first()
                    .is_some_and(|room| room.names == "alice" && !room.joined)
        })
    })
    .await;

    post(&mut alice, "@bob on t'attend").await;
    let view = bob
        .wait("carte avec le vocal", |view| {
            busy(view).is_some_and(|busy| {
                busy.cards.first().is_some_and(|card| {
                    card.voice
                        .as_ref()
                        .is_some_and(|voice| voice.text == "salon · 1 en vocal")
                })
            })
        })
        .await;
    let card = &busy(&view).expect("accueil ordinaire").cards[0];
    let room = card.voice.as_ref().expect("salon occupé").channel;
    bob.send(Intent::JoinFromHome(card.server, room));
    bob.wait("Bob en vocal dans le salon", |view| {
        view.voice
            .as_ref()
            .is_some_and(|bar| bar.server == card.server)
            && shown(view).is_some_and(|server| {
                server
                    .groups
                    .iter()
                    .flat_map(|group| &group.channels)
                    .any(|item| item.id == room && item.participants.len() == 2)
            })
    })
    .await;

    stop(alice, bob, server).await;
}
