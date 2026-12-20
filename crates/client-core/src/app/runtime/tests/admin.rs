//! Administration and identity end to end: menu on the server name
//! according to the role (F65), admin token → admin menu (F42, F40),
//! create a channel (F13), change its bitrate
//! (F26), ban for a duration (F41), history and access of a channel
//! (F57, F73); identity export then import → same user on the
//! server side (F03), confirmed removal of the server (F70).

use disvoice_protocol::UserId;

use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, AdminTab, BanChoice, Field, Intent, SettingsTab, Step};
use crate::app::view::{
    AdminChannelView, AdminView, AppView, ChannelKindView, ChannelSettingView, IdentityView,
    MainView, ModalView, ServerMenuItem, SettingsView,
};

pub(super) fn admin_view(view: &AppView) -> Option<&AdminView> {
    match &view.modal {
        Some(ModalView::Admin(admin)) => Some(admin),
        _ => None,
    }
}

/// Identity part of the "Profile" tab of the settings page (F63).
fn identity_view(view: &AppView) -> Option<&IdentityView> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::Profile(profile) => Some(&profile.identity),
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Notifications(_)
            | SettingsView::Appearance(_)
            | SettingsView::About(_) => None,
        },
        _ => None,
    }
}

/// Opens the settings page on the "Profile" tab (F61, F63).
fn open_identity(client: &Client) {
    client.send(Intent::OpenSettings);
    client.send(Intent::ShowSettingsTab(SettingsTab::Profile));
}

fn token_error(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::AdminToken(token)) => token.error.as_deref(),
        _ => None,
    }
}

/// Entries of the menu on the server name (F65), opened then closed.
async fn server_menu(client: &mut Client) -> Vec<ServerMenuItem> {
    client.send(Intent::ToggleServerMenu);
    let view = client
        .wait("server menu open", |view| {
            shown(view).is_some_and(|server| server.menu.is_some())
        })
        .await;
    client.send(Intent::ToggleServerMenu);
    client
        .wait("server menu closed", |view| {
            shown(view).is_some_and(|server| server.menu.is_none())
        })
        .await;
    shown(&view)
        .and_then(|server| server.menu.clone())
        .expect("menu entries")
}

/// Becomes admin through the first-start token, typed from the server
/// menu (F65), which then offers administration; a wrong token
/// is refused readably.
pub(super) async fn redeem(client: &mut Client, token: &str) {
    assert_eq!(
        server_menu(client).await,
        [
            ServerMenuItem::CopyInvite,
            ServerMenuItem::AdminToken,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove
        ]
    );
    let server = shown(&client.views.borrow())
        .map(|server| server.id)
        .expect("server displayed");
    client.send(Intent::ToggleServerMenu);
    client.send(ServerMenuItem::AdminToken.intent(server));
    client.send(Intent::Edit(Field::AdminToken, "00".repeat(16)));
    client.send(Intent::RedeemToken);
    client
        .wait("token refused", |view| {
            token_error(view) == Some("Jeton invalide ou déjà utilisé")
        })
        .await;
    client.send(Intent::Edit(Field::AdminToken, token.to_owned()));
    client.send(Intent::RedeemToken);
    client
        .wait("devenu admin", |view| {
            view.modal.is_none() && shown(view).is_some_and(|server| server.admin)
        })
        .await;
    assert_eq!(
        server_menu(client).await,
        [
            ServerMenuItem::CopyInvite,
            ServerMenuItem::Administration,
            ServerMenuItem::ServerPhoto,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove
        ]
    );
}

/// Identifier of the user, read in the admin menu.
async fn own_id(client: &mut Client) -> UserId {
    client.send(Intent::Admin(AdminIntent::Open));
    client.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let view = client
        .wait("membres", |view| {
            admin_view(view).is_some_and(|admin| admin.tab == AdminTab::Members)
        })
        .await;
    let me = admin_view(&view)
        .and_then(|admin| admin.members.iter().find(|member| member.me))
        .expect("oneself among the members")
        .id;
    client.send(Intent::Cancel);
    me
}

/// F13, F26: creates a voice channel then raises its bitrate.
async fn create_voice_channel_and_raise_bitrate(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Edit(Field::NewChannel, "raid".into()));
    alice.send(Intent::Admin(AdminIntent::SetNewChannelKind(
        ChannelKindView::Voice,
    )));
    alice.send(Intent::Admin(AdminIntent::CreateChannel));
    let view = alice
        .wait("channel created", |view| {
            admin_view(view).is_some_and(|admin| admin.channels.iter().any(|c| c.name == "raid"))
        })
        .await;
    let raid = admin_view(&view)
        .and_then(|admin| admin.channels.iter().find(|c| c.name == "raid"))
        .expect("raid")
        .id;
    alice.send(Intent::Admin(AdminIntent::StepBitrate(raid, Step::Up)));
    bob.wait("canal visible chez Bob", |view| {
        channel(view, "raid").is_some()
    })
    .await;
    alice
        .wait("bitrate at 80 kbit/s", |view| {
            admin_view(view).is_some_and(|admin| {
                admin
                    .channels
                    .iter()
                    .any(|c| c.id == raid && c.bitrate.as_deref() == Some("80 kbit/s"))
            })
        })
        .await;
}

/// Identifier of an online member, read in the admin menu
/// (left open on the members tab).
pub(super) async fn member_id(admin: &mut Client, nickname: &str) -> UserId {
    admin.send(Intent::Admin(AdminIntent::Open));
    admin.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let view = admin
        .wait("membre en ligne", |view| {
            admin_view(view).is_some_and(|panel| {
                panel.tab == AdminTab::Members
                    && panel.members.iter().any(|m| m.nickname == nickname)
            })
        })
        .await;
    admin_view(&view)
        .and_then(|panel| panel.members.iter().find(|m| m.nickname == nickname))
        .expect("membre")
        .id
}

/// F41: bans Bob for two hours; he is disconnected with the end date.
async fn ban_for_two_hours(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::StartBan(bob_id)));
    alice.send(Intent::Admin(AdminIntent::SelectBan(BanChoice::Custom)));
    alice.send(Intent::Edit(Field::BanDuration, "2h".into()));
    alice.send(Intent::Submit(Field::BanDuration));
    bob.wait("Bob banned for a duration", |view| match &view.main {
        MainView::Offline(offline) => offline.status.starts_with("Banni jusqu'au"),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Server(_) => false,
    })
    .await;
    alice
        .wait("Bob is no longer online", |view| {
            admin_view(view).is_some_and(|admin| admin.members.iter().all(|m| m.nickname != "bob"))
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn token_then_channel_bitrate_and_timed_ban() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    // F65: Bob, who stayed a member, has only the admin token in his menu.
    assert_eq!(
        server_menu(&mut bob).await,
        [
            ServerMenuItem::CopyInvite,
            ServerMenuItem::AdminToken,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove
        ]
    );

    create_voice_channel_and_raise_bitrate(&mut alice, &mut bob).await;
    ban_for_two_hours(&mut alice, &mut bob).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Row of a channel in the open admin menu.
pub(super) fn admin_channel<'a>(view: &'a AppView, name: &str) -> Option<&'a AdminChannelView> {
    admin_view(view)?
        .channels
        .iter()
        .find(|row| row.name == name)
}

fn history(row: &AdminChannelView) -> &ChannelSettingView {
    &row.history
}

fn audience(row: &AdminChannelView) -> &ChannelSettingView {
    &row.audience
}

/// Clicks a channel setting's button (F57, F73) and waits for the
/// new value in the menu.
async fn toggle_channel(
    alice: &mut Client,
    name: &str,
    setting: fn(&AdminChannelView) -> &ChannelSettingView,
    expected: &str,
) {
    let view = alice
        .wait("channel in the menu", |view| {
            admin_channel(view, name).is_some()
        })
        .await;
    let row = admin_channel(&view, name).expect("canal");
    alice.send(Intent::Admin(setting(row).action.clone()));
    alice
        .wait(expected, |view| {
            admin_channel(view, name).is_some_and(|row| setting(row).label == expected)
        })
        .await;
}

/// The displayed chat shows a message with this text.
fn chat_shows(view: &AppView, body: &str) -> bool {
    shown(view)
        .and_then(|server| server.chat())
        .is_some_and(|chat| chat.messages.iter().any(|message| message.body == body))
}

/// F57, F73: Alice sets the history and access of "accueil" from
/// the application; Bob, who arrived after his message, reads it, then no longer
/// sees the channel as long as it is reserved to admins.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn channel_history_and_audience_set_from_the_app() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Edit(Field::Composer, "bienvenue".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message sent", |view| chat_shows(view, "bienvenue"))
        .await;

    alice.send(Intent::Admin(AdminIntent::Open));
    toggle_channel(&mut alice, "accueil", history, "Historique complet").await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    bob.send(Intent::SelectChannel(accueil));
    bob.wait("earlier message read by Bob", |view| {
        chat_shows(view, "bienvenue")
    })
    .await;

    toggle_channel(&mut alice, "accueil", audience, "Réservé aux admins").await;
    bob.wait("channel hidden from Bob", |view| {
        channel(view, "accueil").is_none()
    })
    .await;
    toggle_channel(&mut alice, "accueil", audience, "Pour tous").await;
    bob.wait("channel given back to Bob", |view| {
        channel(view, "accueil").is_some()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F03: exports the identity to `file`.
pub(super) async fn export_identity(client: &mut Client, file: &std::path::Path) {
    open_identity(client);
    client.send(Intent::PathChosen(file.to_path_buf()));
    client.send(Intent::ExportIdentity);
    client
        .wait("identity exported", |view| {
            identity_view(view).is_some_and(|identity| identity.message.is_some())
        })
        .await;
    client.send(Intent::Cancel);
}

/// F03: imports the identity from a file, after the warning.
pub(super) async fn import_identity(carol: &mut Client, file: &std::path::Path) {
    open_identity(carol);
    carol.send(Intent::Edit(
        Field::IdentityPath,
        file.display().to_string(),
    ));
    carol.send(Intent::ImportIdentity);
    carol
        .wait("avertissement avant remplacement", |view| {
            identity_view(view).is_some_and(|identity| identity.confirm.is_some())
        })
        .await;
    carol.send(Intent::ConfirmImport);
    carol
        .wait("identity imported", |view| {
            identity_view(view).is_some_and(|identity| identity.message.is_some())
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn exported_identity_imported_elsewhere_is_the_same_user() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let alice_id = own_id(&mut alice).await;

    let backup = tempfile::tempdir().expect("dossier temporaire");
    let file = backup.path().join("sauvegarde-identite.json");
    export_identity(&mut alice, &file).await;
    alice.shutdown().await;

    // Another machine, with its own identity generated at launch, where the
    // server is already registered under the nickname "carol".
    let mut carol = Client::launch().await;
    carol.add_server(&server, "carol").await;
    import_identity(&mut carol, &file).await;
    carol.send(Intent::Cancel);
    // The server knows the imported identity and keeps its nickname
    // (F279): the reconnection is accepted as Alice, whatever nickname the
    // entry of the server kept.
    let view = carol
        .wait("server listed", |view| !view.servers.is_empty())
        .await;
    carol.send(Intent::SelectServer(view.servers[0].id));
    carol
        .wait("same role as Alice", |view| {
            shown(view).is_some_and(|server| server.admin)
        })
        .await;
    assert_eq!(own_id(&mut carol).await, alice_id);

    carol.shutdown().await;
    server.shutdown().await;
}
