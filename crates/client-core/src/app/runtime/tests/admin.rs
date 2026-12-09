//! Administration et identité de bout en bout : menu sur le nom du serveur
//! selon le rôle (F65), jeton admin → menu d'administration (F42, F40),
//! créer un canal (F13), changer son débit
//! (F26), bannir pour une durée (F41), historique et accès d'un canal
//! (F57, F73) ; export puis import de l'identité → même utilisateur côté
//! serveur (F03), retrait confirmé du serveur (F70).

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

/// Onglet « Identité » de la page de réglages (F63).
fn identity_view(view: &AppView) -> Option<&IdentityView> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::Identity(identity) => Some(identity),
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Appearance(_)
            | SettingsView::About(_) => None,
        },
        _ => None,
    }
}

/// Ouvre la page de réglages sur l'onglet « Identité » (F61, F63).
fn open_identity(client: &Client) {
    client.send(Intent::OpenSettings);
    client.send(Intent::ShowSettingsTab(SettingsTab::Identity));
}

fn token_error(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::AdminToken(token)) => token.error.as_deref(),
        _ => None,
    }
}

/// Entrées du menu sur le nom du serveur (F65), ouvert puis refermé.
async fn server_menu(client: &mut Client) -> Vec<ServerMenuItem> {
    client.send(Intent::ToggleServerMenu);
    let view = client
        .wait("menu du serveur ouvert", |view| {
            shown(view).is_some_and(|server| server.menu.is_some())
        })
        .await;
    client.send(Intent::ToggleServerMenu);
    client
        .wait("menu du serveur fermé", |view| {
            shown(view).is_some_and(|server| server.menu.is_none())
        })
        .await;
    shown(&view)
        .and_then(|server| server.menu.clone())
        .expect("entrées du menu")
}

/// Devient admin par le jeton du premier démarrage, saisi depuis le menu
/// du serveur (F65), qui propose ensuite l'administration ; un jeton faux
/// est refusé lisiblement.
pub(super) async fn redeem(client: &mut Client, token: &str) {
    assert_eq!(
        server_menu(client).await,
        [
            ServerMenuItem::CopyInvite,
            ServerMenuItem::AdminToken,
            ServerMenuItem::Remove
        ]
    );
    let server = shown(&client.views.borrow())
        .map(|server| server.id)
        .expect("serveur affiché");
    client.send(Intent::ToggleServerMenu);
    client.send(ServerMenuItem::AdminToken.intent(server));
    client.send(Intent::Edit(Field::AdminToken, "00".repeat(16)));
    client.send(Intent::RedeemToken);
    client
        .wait("jeton refusé", |view| {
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
            ServerMenuItem::Remove
        ]
    );
}

/// Identifiant de l'utilisateur, lu dans le menu d'administration.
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
        .expect("soi-même parmi les membres")
        .id;
    client.send(Intent::Cancel);
    me
}

/// F13, F26 : crée un canal vocal puis monte son débit.
async fn create_voice_channel_and_raise_bitrate(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Edit(Field::NewChannel, "raid".into()));
    alice.send(Intent::Admin(AdminIntent::SetNewChannelKind(
        ChannelKindView::Voice,
    )));
    alice.send(Intent::Admin(AdminIntent::CreateChannel));
    let view = alice
        .wait("canal créé", |view| {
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
        .wait("débit à 80 kbit/s", |view| {
            admin_view(view).is_some_and(|admin| {
                admin
                    .channels
                    .iter()
                    .any(|c| c.id == raid && c.bitrate.as_deref() == Some("80 kbit/s"))
            })
        })
        .await;
}

/// Identifiant d'un membre en ligne, lu dans le menu d'administration
/// (laissé ouvert sur l'onglet des membres).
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

/// F41 : bannit Bob pour deux heures ; il est déconnecté avec la date de fin.
async fn ban_for_two_hours(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::StartBan(bob_id)));
    alice.send(Intent::Admin(AdminIntent::SelectBan(BanChoice::Custom)));
    alice.send(Intent::Edit(Field::BanDuration, "2h".into()));
    alice.send(Intent::Submit(Field::BanDuration));
    bob.wait("Bob banni pour une durée", |view| match &view.main {
        MainView::Offline(offline) => offline.status.starts_with("Banni jusqu'au"),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Server(_) => false,
    })
    .await;
    alice
        .wait("Bob n'est plus en ligne", |view| {
            admin_view(view).is_some_and(|admin| admin.members.iter().all(|m| m.nickname != "bob"))
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn token_then_channel_bitrate_and_timed_ban() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    // F65 : Bob, resté membre, n'a que le jeton admin dans son menu.
    assert_eq!(
        server_menu(&mut bob).await,
        [
            ServerMenuItem::CopyInvite,
            ServerMenuItem::AdminToken,
            ServerMenuItem::Remove
        ]
    );

    create_voice_channel_and_raise_bitrate(&mut alice, &mut bob).await;
    ban_for_two_hours(&mut alice, &mut bob).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Ligne d'un canal dans le menu d'administration ouvert.
fn admin_channel<'a>(view: &'a AppView, name: &str) -> Option<&'a AdminChannelView> {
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

/// Clique le bouton d'un réglage du canal (F57, F73) et attend la
/// nouvelle valeur dans le menu.
async fn toggle_channel(
    alice: &mut Client,
    name: &str,
    setting: fn(&AdminChannelView) -> &ChannelSettingView,
    expected: &str,
) {
    let view = alice
        .wait("canal dans le menu", |view| {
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

/// Le chat affiché montre un message de ce texte.
fn chat_shows(view: &AppView, body: &str) -> bool {
    shown(view)
        .and_then(|server| server.chat())
        .is_some_and(|chat| chat.messages.iter().any(|message| message.body == body))
}

/// F57, F73 : Alice règle l'historique et l'accès d'« accueil » depuis
/// l'application ; Bob, arrivé après son message, le lit, puis ne voit
/// plus le canal tant qu'il est réservé aux admins.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn channel_history_and_audience_set_from_the_app() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Edit(Field::Composer, "bienvenue".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message envoyé", |view| chat_shows(view, "bienvenue"))
        .await;

    alice.send(Intent::Admin(AdminIntent::Open));
    toggle_channel(&mut alice, "accueil", history, "Historique complet").await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    bob.send(Intent::SelectChannel(accueil));
    bob.wait("message antérieur lu par Bob", |view| {
        chat_shows(view, "bienvenue")
    })
    .await;

    toggle_channel(&mut alice, "accueil", audience, "Réservé aux admins").await;
    bob.wait("canal caché à Bob", |view| {
        channel(view, "accueil").is_none()
    })
    .await;
    toggle_channel(&mut alice, "accueil", audience, "Pour tous").await;
    bob.wait("canal rendu à Bob", |view| {
        channel(view, "accueil").is_some()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F03 : importe l'identité d'un fichier, après l'avertissement.
async fn import_identity(carol: &mut Client, file: &std::path::Path) {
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
        .wait("identité importée", |view| {
            identity_view(view).is_some_and(|identity| identity.message.is_some())
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn exported_identity_imported_elsewhere_is_the_same_user() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let alice_id = own_id(&mut alice).await;

    let backup = tempfile::tempdir().expect("dossier temporaire");
    let file = backup.path().join("sauvegarde-identite.json");
    open_identity(&alice);
    alice.send(Intent::PathChosen(file.clone()));
    alice.send(Intent::ExportIdentity);
    alice
        .wait("identité exportée", |view| {
            identity_view(view).is_some_and(|identity| identity.message.is_some())
        })
        .await;
    alice.shutdown().await;

    // Un autre poste, avec sa propre identité générée au lancement, où le
    // serveur est déjà enregistré sous le pseudo « carol ».
    let mut carol = Client::launch().await;
    carol.add_server(&server, "carol").await;
    import_identity(&mut carol, &file).await;
    carol.send(Intent::Cancel);
    // « carol » reste lié à l'ancienne identité (F04) : la reconnexion est
    // refusée et l'écran dit quoi faire.
    let view = carol
        .wait("pseudo refusé, expliqué", |view| {
            view.servers
                .iter()
                .any(|item| item.status.contains("importé une identité"))
        })
        .await;
    carol.send(Intent::RemoveServer(view.servers[0].id));
    carol
        .wait("retrait à confirmer", |view| {
            matches!(view.modal, Some(ModalView::RemoveServer(_)))
        })
        .await;
    carol.send(Intent::ConfirmRemoveServer);
    // Le pseudo de l'identité importée : c'est bien celui d'Alice.
    carol.add_server(&server, "alice").await;
    carol
        .wait("même rôle qu'Alice", |view| {
            shown(view).is_some_and(|server| server.admin)
        })
        .await;
    assert_eq!(own_id(&mut carol).await, alice_id);

    carol.shutdown().await;
    server.shutdown().await;
}
