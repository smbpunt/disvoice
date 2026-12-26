//! Categories and channels (F10, F11, F13) and bitrate per channel (F26): managed
//! by admins, broadcast to everyone, kept after restart.

mod common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelId, ChannelInfo, ChannelKind,
    ChannelName, ChannelType, ErrorCode, HistoryMode, MessageBody, Position, ServerMessage,
};
use support::{rejection, wait_for};

fn category_name(text: &str) -> CategoryName {
    CategoryName::new(text).unwrap()
}

fn channel_name(text: &str) -> ChannelName {
    ChannelName::new(text).unwrap()
}

/// Waits for the next broadcast layout.
async fn next_layout(connection: &mut Connection) -> (Vec<(CategoryId, String)>, Vec<ChannelInfo>) {
    match wait_for(connection, |m| {
        matches!(m, ServerMessage::LayoutChanged { .. })
    })
    .await
    {
        ServerMessage::LayoutChanged {
            categories,
            channels,
        } => (
            categories
                .into_iter()
                .map(|c| (c.id, c.name.as_str().to_owned()))
                .collect(),
            channels,
        ),
        other => unreachable!("{other:?}"),
    }
}

fn names(channels: &[ChannelInfo]) -> Vec<(&str, Option<CategoryId>, u32)> {
    channels
        .iter()
        .map(|c| (c.name.as_str(), c.category_id, c.position.0))
        .collect()
}

fn find(channels: &[ChannelInfo], name: &str) -> ChannelId {
    channels
        .iter()
        .find(|c| c.name.as_str() == name)
        .unwrap()
        .id
}

/// F10, F11, F13: an admin creates, renames, moves and deletes; all
/// connected users receive the new layout, which survives the restart.
#[tokio::test]
async fn admin_manages_layout_and_everyone_sees_it() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let member_client = Client::new();
    let mut member = member_client
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();

    chief.create_category(category_name("Jeux")).await.unwrap();
    let (categories, _) = next_layout(&mut member).await;
    let games = categories[0].0;
    chief
        .create_category(category_name("Divers"))
        .await
        .unwrap();
    let (categories, _) = next_layout(&mut member).await;
    let misc = categories[1].0;
    let voice = ChannelType::Voice;
    chief
        .create_channel(Some(games), channel_name("salon"), voice)
        .await
        .unwrap();
    chief
        .create_channel(Some(games), channel_name("partie"), voice)
        .await
        .unwrap();
    chief
        .create_channel(None, channel_name("accueil"), ChannelType::Text)
        .await
        .unwrap();
    next_layout(&mut member).await;
    next_layout(&mut member).await;
    let (_, channels) = next_layout(&mut member).await;
    assert_eq!(
        names(&channels),
        [
            ("accueil", None, 0),
            ("salon", Some(games), 0),
            ("partie", Some(games), 1)
        ]
    );
    // F11: a voice channel takes the default bitrate, a text channel has none.
    let default_voice = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::default(),
        share: disvoice_protocol::SharePolicy::Everyone,
        bitrate: Bitrate::DEFAULT,
        webcam: disvoice_protocol::SharePolicy::Everyone,
    };
    assert_eq!(channels[1].kind, default_voice);
    assert_eq!(channels[0].kind, ChannelKind::Text);
    // F53, F73: a channel created from the client is in "since arrival"
    // and open to everyone.
    assert!(channels.iter().all(|channel| {
        channel.history == HistoryMode::SinceJoin && channel.audience == ChannelAudience::Everyone
    }));

    let salon = find(&channels, "salon");
    chief
        .rename_channel(salon, channel_name("grand salon"))
        .await
        .unwrap();
    chief
        .move_channel(salon, Some(misc), Position(0))
        .await
        .unwrap();
    chief.move_category(misc, Position(0)).await.unwrap();
    chief
        .rename_category(games, category_name("Jeux vidéo"))
        .await
        .unwrap();
    for _ in 0..3 {
        next_layout(&mut member).await;
    }
    let (categories, channels) = next_layout(&mut member).await;
    assert_eq!(
        categories,
        [
            (misc, "Divers".to_owned()),
            (games, "Jeux vidéo".to_owned())
        ]
    );
    assert_eq!(
        names(&channels),
        [
            ("accueil", None, 0),
            ("grand salon", Some(misc), 0),
            ("partie", Some(games), 0)
        ]
    );

    // Deleting a category moves its channels out of any category.
    chief.delete_category(misc).await.unwrap();
    let (categories, channels) = next_layout(&mut member).await;
    assert_eq!(categories.len(), 1);
    assert_eq!(
        names(&channels),
        [
            ("accueil", None, 0),
            ("grand salon", None, 1),
            ("partie", Some(games), 0)
        ]
    );
    member.close().await.unwrap();
    chief.close().await.unwrap();
    server.shutdown().await;

    let restarted = start_server(config_with_admin(&admin, ""), data.path()).await;
    let again = member_client
        .connect(restarted.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(again.welcome().server.channels, channels);
    restarted.shutdown().await;
}

/// F26: the bitrate is set on a voice channel only, and persists.
#[tokio::test]
async fn bitrate_is_set_on_voice_channels_only() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let extra = "[[channels]]\nname = \"vocal\"\ntype = \"voice\"\n\
                 [[channels]]\nname = \"texte\"\ntype = \"text\"";
    let server = start_server(config_with_admin(&admin, extra), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channels = chief.welcome().server.channels.clone();
    let (voice, text) = (find(&channels, "vocal"), find(&channels, "texte"));
    let bitrate = Bitrate::from_kbps(96).unwrap();

    chief.set_channel_bitrate(voice, bitrate).await.unwrap();
    let (_, channels) = next_layout(&mut chief).await;
    assert_eq!(
        channels[0].kind,
        ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: disvoice_protocol::SharePolicy::Everyone,
            bitrate,
            webcam: disvoice_protocol::SharePolicy::Everyone,
        }
    );
    assert_eq!(
        rejection(chief.set_channel_bitrate(text, bitrate).await),
        ErrorCode::InvalidState
    );
    let unknown = ChannelId::new(999).unwrap();
    assert_eq!(
        rejection(chief.set_channel_bitrate(unknown, bitrate).await),
        ErrorCode::NotFound
    );
    chief.close().await.unwrap();
    server.shutdown().await;

    let restarted = start_server(config_with_admin(&admin, extra), data.path()).await;
    let again = admin
        .connect(restarted.local_addr(), "chef", None)
        .await
        .unwrap();
    assert_eq!(
        again.welcome().server.channels[0].kind,
        ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: disvoice_protocol::SharePolicy::Everyone,
            bitrate,
            webcam: disvoice_protocol::SharePolicy::Everyone,
        }
    );
    restarted.shutdown().await;
}

/// Deleting a channel deletes its history; an unknown identifier
/// answers `not_found`.
#[tokio::test]
async fn deleting_a_channel_deletes_its_history() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let extra = "[[channels]]\nname = \"texte\"\ntype = \"text\"";
    let server = start_server(config_with_admin(&admin, extra), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channel = chief.welcome().server.channels[0].id;
    chief
        .send_message(channel, MessageBody::new("bientôt effacé").unwrap())
        .await
        .unwrap();
    chief.delete_channel(channel).await.unwrap();
    let (_, channels) = next_layout(&mut chief).await;
    assert!(channels.is_empty());
    assert_eq!(
        rejection(chief.fetch_history(channel, None).await),
        ErrorCode::NotFound
    );
    assert_eq!(
        rejection(chief.delete_channel(channel).await),
        ErrorCode::NotFound
    );
    let unknown = CategoryId::new(999).unwrap();
    let create = chief
        .create_channel(Some(unknown), channel_name("x"), ChannelType::Text)
        .await;
    assert_eq!(rejection(create), ErrorCode::NotFound);
    server.shutdown().await;
}
