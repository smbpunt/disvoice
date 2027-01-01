//! Formatting per channel (F199), against a real server: set by an
//! admin, refused to a member, announced by `layout_changed`, followed between
//! the mirror file and the clients, and described by the plan.

mod common;
mod config_common;
mod mirror_common;
mod policy_common;
mod support;

use common::Client;
use common::settings::set_in;
use config_common::{Target, channel, setup};
use disvoice_protocol::{
    ChangeAction, ChannelFormatting, ChannelId, ChannelInfo, ChannelName, ChannelType,
    ClientMessage, ErrorCode, SettingValue,
};
use mirror_common::{Paths, channel_block, has_channel, layout_until, mirror_file, start_mirrored};
use policy_common::ask;

fn set(channel_id: ChannelId, formatting: ChannelFormatting) -> ClientMessage {
    set_in(channel_id, SettingValue::Formatting { formatting })
}

fn formatting_of(channels: &[ChannelInfo], id: ChannelId) -> Option<ChannelFormatting> {
    channels
        .iter()
        .find(|channel| channel.id == id)
        .map(|channel| channel.formatting)
}

/// An admin disables formatting: everyone receives `layout_changed`;
/// a member is refused and nothing changes.
#[tokio::test]
async fn an_admin_sets_formatting_and_a_member_is_refused() {
    let mut setup = setup().await;
    config_common::apply(
        &mut setup.chief,
        &Target::new(&setup.admin, &channel(None, "général", "text")),
    )
    .await;
    let general = ChannelId::new(1).unwrap();
    let (_client, mut member) = setup.member("membre").await;
    let welcome = &member.welcome().server.channels;
    assert_eq!(
        formatting_of(welcome, general),
        Some(ChannelFormatting::Enabled)
    );
    let (refused, _) = ask(&mut member, set(general, ChannelFormatting::Disabled)).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let (done, _) = ask(&mut setup.chief, set(general, ChannelFormatting::Disabled)).await;
    assert_eq!(done, Ok(()));
    let disabled = |channels: &[ChannelInfo]| {
        formatting_of(channels, general) == Some(ChannelFormatting::Disabled)
    };
    layout_until(&mut member, disabled).await;
    let config = setup.chief.get_config().await.unwrap();
    assert!(
        config.toml.as_str().contains("formatting = \"disabled\""),
        "{}",
        config.toml.as_str()
    );
    // An unknown channel: `not_found`, like the other settings.
    let unknown = ChannelId::new(99).unwrap();
    let (missing, _) = ask(&mut setup.chief, set(unknown, ChannelFormatting::Enabled)).await;
    assert_eq!(missing, Err(ErrorCode::NotFound));
}

/// The plan describes the formatting change, without applying anything.
#[tokio::test]
async fn the_plan_describes_a_formatting_change() {
    let mut setup = setup().await;
    let created = Target::new(&setup.admin, &channel(None, "général", "text"));
    config_common::apply(&mut setup.chief, &created).await;
    let config = setup.chief.get_config().await.unwrap();
    let blocks = channel(Some(1), "général", "text") + "formatting = \"disabled\"\n";
    let target = Target::new(&setup.admin, &blocks);
    let plan = setup
        .chief
        .plan_config(target.text(), config.revision)
        .await
        .unwrap();
    assert_eq!(plan.changes.len(), 1, "{:?}", plan.changes);
    assert_eq!(plan.changes[0].action, ChangeAction::Modify);
    assert!(
        plan.changes[0]
            .summary
            .as_str()
            .contains("mise en forme désactivée"),
        "{}",
        plan.changes[0].summary.as_str()
    );
}

/// Set by a client, formatting is written into the file;
/// set in the file, it is applied live.
#[tokio::test]
async fn formatting_follows_between_the_file_and_the_clients() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "général", "text"),
    ));
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    // A channel whose line is not written keeps its default value.
    paths.file_until(|text| has_channel(text, 1)).await;
    let welcome = &chief.welcome().server.channels;
    let general = ChannelId::new(1).unwrap();
    assert_eq!(
        formatting_of(welcome, general),
        Some(ChannelFormatting::Enabled)
    );
    let (done, _) = ask(&mut chief, set(general, ChannelFormatting::Disabled)).await;
    assert_eq!(done, Ok(()));
    let text = paths
        .file_until(|text| text.contains("formatting = \"disabled\""))
        .await;
    assert!(text.contains("# Le canal général."), "{text}");

    paths.write(&text.replace("formatting = \"disabled\"", "formatting = \"enabled\""));
    let enabled = |channels: &[ChannelInfo]| {
        formatting_of(channels, general) == Some(ChannelFormatting::Enabled)
    };
    layout_until(&mut chief, enabled).await;
    server.shutdown().await;
}

/// An unknown value is refused by the plan, which names the field.
#[tokio::test]
async fn an_unknown_formatting_word_is_refused() {
    let mut setup = setup().await;
    let config = setup.chief.get_config().await.unwrap();
    let blocks = channel(None, "général", "text") + "formatting = \"markdown\"\n";
    let target = Target::new(&setup.admin, &blocks);
    let plan = setup
        .chief
        .plan_config(target.text(), config.revision)
        .await;
    match support::rejection(plan) {
        ErrorCode::InvalidConfig { message, .. } => {
            assert!(message.contains("formatting"), "{message}");
        }
        other => panic!("invalid_config expected, got {other:?}"),
    }
}

/// A channel created from a client, text or voice, is born with
/// formatting enabled (F199); the setting also applies to the chat of a
/// voice channel, and everyone receives it through `layout_changed`.
#[tokio::test]
async fn new_text_and_voice_channels_start_enabled_and_voice_switches_too() {
    let mut setup = setup().await;
    let (_client, mut member) = setup.member("membre").await;
    for (name, channel_type) in [("texte", ChannelType::Text), ("vocal", ChannelType::Voice)] {
        let request = ClientMessage::CreateChannel {
            category_id: None,
            name: ChannelName::new(name).unwrap(),
            channel_type,
        };
        let (done, _) = ask(&mut setup.chief, request).await;
        assert_eq!(done, Ok(()));
    }
    let named = |channels: &[ChannelInfo], name: &str| {
        channels
            .iter()
            .find(|channel| channel.name.as_str() == name)
            .map(|channel| (channel.id, channel.formatting))
    };
    let both = |channels: &[ChannelInfo]| {
        named(channels, "texte").is_some() && named(channels, "vocal").is_some()
    };
    let channels = layout_until(&mut member, both).await;
    let (_, text) = named(&channels, "texte").unwrap();
    let (voice_id, voice) = named(&channels, "vocal").unwrap();
    assert_eq!(text, ChannelFormatting::Enabled);
    assert_eq!(voice, ChannelFormatting::Enabled);
    let (done, _) = ask(&mut setup.chief, set(voice_id, ChannelFormatting::Disabled)).await;
    assert_eq!(done, Ok(()));
    layout_until(&mut member, |channels| {
        formatting_of(channels, voice_id) == Some(ChannelFormatting::Disabled)
    })
    .await;
}
