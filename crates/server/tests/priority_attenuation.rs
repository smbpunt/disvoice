//! Attenuation of the priority speaker against a real server (F437, F438):
//! set by an admin or by the configuration file, each keeping the other up
//! to date, told to everyone and given in `welcome`.

mod common;
mod files_common;
mod mirror_common;
mod raw_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ConfigEvent, ConfigRequest, ConfigText, DeletionPolicy, ErrorCode,
    PriorityAttenuation, PriorityEvent, PriorityRequest, Role, ServerMessage,
};
use files_common::Session;
use mirror_common::{Paths, SETTLE, log_until, mirror_file, start_mirrored};

fn percent(value: u32) -> PriorityAttenuation {
    PriorityAttenuation::from_percent(value).unwrap()
}

/// `set_priority_attenuation`, and what was heard before the answer.
async fn set(session: &mut Session, value: u32) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = PriorityRequest::SetPriorityAttenuation {
        percent: percent(value),
    };
    session.ask(ClientMessage::Priority(request)).await
}

fn attenuation_of(message: &ServerMessage) -> Option<u32> {
    match message {
        ServerMessage::Priority(PriorityEvent::PriorityAttenuationChanged { percent }) => {
            Some(percent.percent())
        }
        _ => None,
    }
}

/// Next attenuation announced to `session`.
async fn next_attenuation(session: &mut Session) -> u32 {
    let message = session.wait_for(|m| attenuation_of(m).is_some()).await;
    attenuation_of(&message).unwrap()
}

/// Attenuation in the `welcome` of a newcomer.
async fn welcomed(server: std::net::SocketAddr, nickname: &str) -> u32 {
    let session = Session::open(server, &Client::new(), nickname).await;
    session.server.priority_attenuation_percent.percent()
}

/// The mirror file of `admin`, with this attenuation.
fn file_with(admin: &Client, value: u32) -> String {
    mirror_file(admin, "").replace(
        "# Les admins.\n",
        &format!("# Ma baisse.\npriority_attenuation_percent = {value}\n# Les admins.\n"),
    )
}

/// F437, F438: 70 % on a new database; a change by an admin is heard by
/// everyone, the admin included, and read by a newcomer; the value already
/// set is acknowledged without being told again.
#[tokio::test]
async fn an_admin_change_reaches_everyone_and_newcomers() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(root.server.priority_attenuation_percent, percent(70));

    set(&mut root, 40).await.0.unwrap();
    // Unchanged, then changed: only the second is told, so 0 comes next.
    set(&mut root, 40).await.0.unwrap();
    set(&mut root, 0).await.0.unwrap();
    for session in [&mut bob, &mut carol] {
        assert_eq!(next_attenuation(session).await, 40);
        assert_eq!(next_attenuation(session).await, 0);
    }
    assert_eq!(welcomed(address, "dave").await, 0);
    server.shutdown().await;
}

/// F438: the admin who sets the attenuation hears it like the others.
#[tokio::test]
async fn the_admin_who_sets_the_attenuation_hears_it() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let (answer, mut heard) = set(&mut root, 100).await;
    answer.unwrap();
    if !heard.iter().any(|m| attenuation_of(m).is_some()) {
        heard.push(root.wait_for(|m| attenuation_of(m).is_some()).await);
    }
    assert_eq!(heard.iter().find_map(attenuation_of), Some(100));
    server.shutdown().await;
}

/// F438: `view_refreshed`, sent to a member just promoted, carries the
/// attenuation of the server.
#[tokio::test]
async fn a_refreshed_view_carries_the_attenuation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    set(&mut root, 40).await.0.unwrap();
    let request = ClientMessage::SetRole {
        user_id: bob.user_id,
        role: Role::Admin,
    };
    root.ask(request).await.0.unwrap();
    let refreshed = bob
        .wait_for(|m| matches!(m, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server: view } = refreshed else {
        unreachable!()
    };
    assert_eq!(view.priority_attenuation_percent, percent(40));
    server.shutdown().await;
}

/// F438: a member is refused, nothing changes and nobody hears anything.
#[tokio::test]
async fn a_member_cannot_set_the_attenuation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(set(&mut bob, 40).await.0, Err(ErrorCode::Forbidden));
    assert_eq!(welcomed(address, "dave").await, 70);
    // The first value heard is that of the admin, not the refused one.
    set(&mut root, 20).await.0.unwrap();
    assert_eq!(next_attenuation(&mut bob).await, 20);
    server.shutdown().await;
}

/// F438: the file and the requests keep each other up to date, both ways,
/// the comments of the file kept.
#[tokio::test]
async fn the_file_and_the_request_keep_each_other_up_to_date() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, 70));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;

    set(&mut root, 30).await.0.unwrap();
    assert_eq!(next_attenuation(&mut bob).await, 30);
    let written = paths
        .file_until(|text| text.contains("priority_attenuation_percent = 30"))
        .await;
    assert!(written.contains("# Ma baisse."), "{written}");

    paths.write(&written.replace(
        "priority_attenuation_percent = 30",
        "priority_attenuation_percent = 90",
    ));
    assert_eq!(next_attenuation(&mut bob).await, 90);
    assert_eq!(welcomed(address, "dave").await, 90);
    server.shutdown().await;
}

/// F438: the attenuation of the file is applied from the first start, and
/// not overwritten by the default of the new database.
#[tokio::test]
async fn the_file_sets_the_attenuation_from_the_first_start() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, 20));
    let server = start_mirrored(&paths).await;
    assert_eq!(welcomed(server.local_addr(), "bob").await, 20);
    server.shutdown().await;
    assert!(
        paths.read().contains("priority_attenuation_percent = 20"),
        "{}",
        paths.read()
    );
}

/// F437: 75 in the file is refused with its line and its reason; the file
/// is left as it is and the value does not change.
#[tokio::test]
async fn the_file_refuses_75() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, 70));
    let server = start_mirrored(&paths).await;
    let invalid = file_with(&admin, 75);
    paths.write(&invalid);
    let file = paths.file.display().to_string();
    let line = log_until(|line| line.contains(&file) && line.contains("invalid")).await;
    assert!(line.contains("« priority_attenuation_percent »"), "{line}");
    assert!(line.contains("de 0 à 100, par pas de 10"), "{line}");
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), invalid);
    assert_eq!(welcomed(server.local_addr(), "bob").await, 70);
    server.shutdown().await;
}

/// F438: `apply_config`, the path of the MCP server and of the bot, reads
/// and sets the attenuation, and refuses 75.
#[tokio::test]
async fn apply_config_sets_the_attenuation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(
        apply(&mut root, 75).await.map_err(|error| match error {
            ErrorCode::InvalidConfig { line, .. } => line.is_some(),
            _ => false,
        }),
        Err(true)
    );
    apply(&mut root, 50).await.unwrap();
    assert_eq!(next_attenuation(&mut bob).await, 50);
    server.shutdown().await;
}

/// Reads the configuration, replaces 70 % by `value` and applies it.
async fn apply(root: &mut Session, value: u32) -> Result<(), ErrorCode> {
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    root.ask(request).await.0.unwrap();
    let config = root
        .wait_for(|m| matches!(m, ServerMessage::Config(ConfigEvent::Config { .. })))
        .await;
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) = config else {
        unreachable!()
    };
    let current = "priority_attenuation_percent = 70";
    assert!(toml.as_str().contains(current), "{}", toml.as_str());
    let wanted = format!("priority_attenuation_percent = {value}");
    let request = ConfigRequest::ApplyConfig {
        toml: ConfigText::new(toml.as_str().replace(current, &wanted)).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Refuse,
    };
    root.ask(ClientMessage::Config(request)).await.0
}
