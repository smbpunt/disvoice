//! Requests that change a part of a group of settings (F624), as an older
//! client sends them, against a real server: what is left out stays as it is,
//! `null` is not « left out », two admins do not undo each other, and the
//! rules are judged on the settings as they would be after the request.

mod common;
mod files_common;
mod raw_common;
mod storage_common;
mod video_settings_common;

use common::{Client, config};
use disvoice_protocol::{
    ClientMessage, ErrorCode, LinkPreviewEvent, LinkPreviewRequest, QuotaBytes, ServerMessage,
    ServerSnapshot,
};
use disvoice_server::{RunningServer, ServerOptions};
use files_common::Session;
use serde_json::{Value, json};
use storage_common::fetch;
use tempfile::TempDir;
use tokio_tungstenite::tungstenite::Message;
use video_settings_common::{heard, welcomed};

/// Server whose settings are none of the defaults, and its two admins.
struct Setup {
    server: RunningServer,
    one: Session,
    two: Session,
    newcomers: u32,
    _data: TempDir,
}

const SETTINGS: &str = "\
share_max_definition = \"1080p\"\nwebcams_per_channel = 5\nwebcam_max_bitrate_kbps = 2000\n\
[[categories]]\nname = \"Jeux\"\n\
[[categories.channels]]\nname = \"général\"\ntype = \"text\"\n\
[storage]\nmax_file_mb = 20\ntotal_quota_mb = 900\nmember_quota_mb = 90\nalert_percent = 70\n\
[link_previews]\nallowed_domains = [\"good.example\"]\nblocked_domains = [\"bad.example\"]\n";

/// 900 MiB: the total quota of [`SETTINGS`].
const TOTAL: u64 = 900 << 20;

async fn setup(total_quota: Option<u64>) -> Setup {
    let data = tempfile::tempdir().unwrap();
    let (one, two) = (Client::new(), Client::new());
    let keys = [&one, &two].map(|client| client.identity.public_key().to_hex());
    let text = format!("admins = [\"{}\", \"{}\"]\n{SETTINGS}", keys[0], keys[1]);
    let options = ServerOptions {
        total_quota: total_quota.map(|bytes| QuotaBytes::new(bytes).unwrap()),
        ..common::options(config(&text), data.path())
    };
    let server = common::start(options).await.unwrap();
    let address = server.local_addr();
    Setup {
        one: Session::open(address, &one, "one").await,
        two: Session::open(address, &two, "two").await,
        server,
        newcomers: 0,
        _data: data,
    }
}

impl Setup {
    /// State read by a newcomer, whom the registry takes after the broadcasts
    /// of the changes already answered.
    async fn newcomer(&mut self) -> ServerSnapshot {
        self.newcomers += 1;
        let nickname = format!("passant{}", self.newcomers);
        welcomed(self.server.local_addr(), &nickname).await
    }
}

/// A group of settings: how it is changed, and read.
#[derive(Debug, Clone, Copy)]
enum Group {
    Storage,
    Videos,
    Previews,
}

const GROUPS: [Group; 3] = [Group::Storage, Group::Videos, Group::Previews];

impl Group {
    /// The request with these fields, as written.
    fn request(self, fields: Value) -> Value {
        let (message_type, fields) = match self {
            Group::Storage => ("set_storage_limits", fields),
            Group::Videos => ("set_video_limits", json!({ "limits": fields })),
            Group::Previews => ("set_link_preview_settings", fields),
        };
        let mut request = json!({ "type": message_type });
        let fields = fields.as_object().unwrap().clone();
        request.as_object_mut().unwrap().extend(fields);
        request
    }

    /// Changes `fields`.
    async fn set(self, session: &mut Session, fields: Value) -> Result<(), ErrorCode> {
        ask(session, self.request(fields)).await.0
    }

    /// The settings stored now.
    async fn read(self, setup: &mut Setup) -> Value {
        match self {
            Group::Storage => {
                let limits = fetch(&mut setup.one).await.unwrap().limits;
                serde_json::to_value(limits).unwrap()
            }
            Group::Videos => serde_json::to_value(setup.newcomer().await.video_limits).unwrap(),
            Group::Previews => {
                let request = LinkPreviewRequest::GetLinkPreviewSettings;
                let (answer, _) = setup.one.ask(ClientMessage::LinkPreview(request)).await;
                answer.unwrap();
                let told = setup.one.wait_for(|m| self.told(m).is_some()).await;
                self.told(&told).unwrap()
            }
        }
    }

    /// The settings that this message announces, those it carries only.
    fn told(self, message: &ServerMessage) -> Option<Value> {
        let value = match (self, message) {
            (Group::Storage, ServerMessage::FileLimitsChanged { limits }) => {
                serde_json::to_value(limits)
            }
            (Group::Videos, message) => {
                serde_json::to_value(video_settings_common::announced(message)?)
            }
            (
                Group::Previews,
                ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(settings)),
            ) => serde_json::to_value(settings),
            (Group::Storage | Group::Previews, _) => return None,
        };
        Some(value.unwrap())
    }

    /// A new value of each setting.
    fn changes(self) -> Value {
        match self {
            Group::Storage => json!({"max_file_bytes": 10_485_760, "total_quota_bytes": null,
                "member_quota_bytes": 50_000_000, "alert_percent": 50}),
            Group::Videos => json!({"share_definition": "p720", "share_frame_rate": 30,
                "share_bitrate": 6000, "webcam_definition": "p480", "webcam_bitrate": 900,
                "webcams_per_channel": 4}),
            Group::Previews => json!({"state": "disabled", "allowed_domains": [],
                "blocked_domains": ["worse.example"]}),
        }
    }
}

/// Sends a request written by hand; its answer, and what came before it.
async fn ask(
    session: &mut Session,
    mut request: Value,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    const NUMBER: u32 = 9_000;
    request["request_id"] = json!(NUMBER);
    let frame = Message::text(request.to_string());
    session.raw.send_raw(frame).await;
    let mut before = Vec::new();
    loop {
        match session.next().await {
            ServerMessage::Ack { request_id } if request_id.0 == NUMBER => {
                return (Ok(()), before);
            }
            ServerMessage::Error { request_id, error } => {
                assert_eq!(request_id.map(|id| id.0), Some(NUMBER));
                return (Err(error), before);
            }
            other => before.push(other),
        }
    }
}

/// F624: each setting sent alone changes, and leaves the others.
#[tokio::test]
async fn each_setting_alone_leaves_the_others() {
    let mut setup = setup(None).await;
    for group in GROUPS {
        let mut expected = group.read(&mut setup).await;
        let changes = group.changes();
        let fields = changes.as_object().unwrap();
        assert_eq!(fields.len(), expected.as_object().unwrap().len());
        for (field, value) in fields {
            assert_ne!(&expected[field], value, "{group:?} {field}");
            expected[field] = value.clone();
            let alone = json!({ field: value });
            assert_eq!(group.set(&mut setup.one, alone).await, Ok(()), "{field}");
            assert_eq!(group.read(&mut setup).await, expected, "{group:?} {field}");
        }
    }
    setup.server.shutdown().await;
}

/// F624, F259: `null` removes a quota, and a quota left out stays.
#[tokio::test]
async fn null_removes_a_quota_and_absent_keeps_it() {
    let mut setup = setup(None).await;
    let before = Group::Storage.read(&mut setup).await;
    for (removed, kept) in [
        ("total_quota_bytes", "member_quota_bytes"),
        ("member_quota_bytes", "total_quota_bytes"),
    ] {
        let alone = json!({ removed: null });
        assert_eq!(Group::Storage.set(&mut setup.one, alone).await, Ok(()));
        let after = Group::Storage.read(&mut setup).await;
        assert_eq!(after[removed], Value::Null);
        assert_eq!(after[kept], before[kept], "{kept}");
        let back = json!({ removed: before[removed] });
        assert_eq!(Group::Storage.set(&mut setup.one, back).await, Ok(()));
        assert_eq!(Group::Storage.read(&mut setup).await, before);
    }
    setup.server.shutdown().await;
}

/// F624: two admins change two settings of a group at the same moment, again
/// and again: both changes stay, and the last settings announced are those
/// stored.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_admins_at_once_keep_both_changes() {
    let mut setup = setup(None).await;
    for round in 0..20_u32 {
        let names = |word: &str| json!([format!("{word}{round}.example")]);
        for (group, first, second) in [
            (
                Group::Storage,
                json!({"max_file_bytes": 10_485_760 + round}),
                json!({"member_quota_bytes": 1_000 + round}),
            ),
            (
                Group::Videos,
                json!({"webcam_bitrate": 600 + round}),
                json!({"share_bitrate": 2_000 + 1_000 * (round % 2), "webcams_per_channel": 1 + round % 16}),
            ),
            (
                Group::Previews,
                json!({"allowed_domains": names("good")}),
                json!({"blocked_domains": names("bad")}),
            ),
        ] {
            let (one, two) = tokio::join!(
                ask(&mut setup.one, group.request(first.clone())),
                ask(&mut setup.two, group.request(second.clone())),
            );
            assert_eq!((one.0, &two.0), (Ok(()), &Ok(())));
            let stored = group.read(&mut setup).await;
            for change in [&first, &second] {
                for (field, value) in change.as_object().unwrap() {
                    assert_eq!(&stored[field], value, "{group:?} {round}");
                }
            }
            setup.newcomer().await;
            let told = two.1.into_iter().chain(heard(&mut setup.two).await);
            let last = told.filter_map(|m| group.told(&m)).next_back().unwrap();
            for (field, value) in last.as_object().unwrap() {
                assert_eq!(&stored[field], value, "{group:?} {round}");
            }
        }
    }
    setup.server.shutdown().await;
}

/// F624, F271: with a total quota set by the environment, the other limits
/// change without it, and a request that would end with another total changes
/// nothing, its other limits included.
#[tokio::test]
async fn a_locked_quota_is_judged_on_the_result() {
    let mut setup = setup(Some(TOTAL)).await;
    let storage = Group::Storage;
    let member = json!({"member_quota_bytes": 1_000});
    assert_eq!(storage.set(&mut setup.one, member).await, Ok(()));
    let before = storage.read(&mut setup).await;
    assert_eq!(before["total_quota_bytes"], json!(TOTAL));
    assert_eq!(before["member_quota_bytes"], json!(1_000));
    for total in [Value::Null, json!(TOTAL + 1)] {
        let mixed = json!({"total_quota_bytes": total, "alert_percent": 10});
        let refused = storage.set(&mut setup.one, mixed).await;
        assert_eq!(refused, Err(ErrorCode::TotalQuotaLocked));
    }
    assert_eq!(storage.read(&mut setup).await, before);
    setup.server.shutdown().await;
}

/// F624: one refused value refuses the whole request, whether the protocol,
/// the database or the form of a domain refuses it; `null` is refused where it
/// has no meaning.
#[tokio::test]
async fn a_refused_value_changes_nothing_else() {
    let mut setup = setup(None).await;
    for (group, fields) in [
        (
            Group::Storage,
            json!({"alert_percent": 10, "total_quota_bytes": u64::MAX}),
        ),
        (
            Group::Storage,
            json!({"alert_percent": 10, "max_file_bytes": null}),
        ),
        (
            Group::Videos,
            json!({"share_bitrate": 4_000, "webcams_per_channel": 17}),
        ),
        (
            Group::Previews,
            json!({"state": "disabled", "blocked_domains": ["xn--a.example"]}),
        ),
    ] {
        let before = group.read(&mut setup).await;
        let refused = group.set(&mut setup.one, fields).await;
        assert_eq!(refused, Err(ErrorCode::MalformedMessage), "{group:?}");
        assert_eq!(group.read(&mut setup).await, before, "{group:?}");
    }
    setup.server.shutdown().await;
}

/// F624: a request that holds no setting, or those already set, is accepted,
/// changes nothing and is told to nobody; it needs the same right as another.
#[tokio::test]
async fn a_request_that_changes_nothing_is_silent() {
    let mut setup = setup(None).await;
    let address = setup.server.local_addr();
    let mut member = Session::open(address, &Client::new(), "alice").await;
    for group in GROUPS {
        let before = group.read(&mut setup).await;
        heard(&mut setup.two).await;
        let refused = group.set(&mut member, json!({})).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden), "{group:?}");
        for fields in [json!({}), before.clone()] {
            assert_eq!(group.set(&mut setup.one, fields).await, Ok(()), "{group:?}");
        }
        assert_eq!(group.read(&mut setup).await, before, "{group:?}");
        setup.newcomer().await;
        let told = heard(&mut setup.two).await;
        assert!(!told.iter().any(|m| group.told(m).is_some()), "{told:?}");
    }
    setup.server.shutdown().await;
}

/// F624: a request about one setting does nothing without it: neither the
/// server loses its password nor the channel its category.
#[tokio::test]
async fn a_lone_setting_left_out_is_refused() {
    let mut setup = setup(None).await;
    let address = setup.server.local_addr();
    let password = json!({"type": "set_server_password", "password": "secret"});
    assert_eq!(ask(&mut setup.one, password).await.0, Ok(()));
    let channel = setup.one.channel("général");
    for request in [
        json!({"type": "set_server_password"}),
        json!({"type": "move_channel", "channel_id": channel, "position": 0, "confirmed": null}),
    ] {
        let refused = ask(&mut setup.one, request).await.0;
        assert_eq!(refused, Err(ErrorCode::MalformedMessage));
    }
    let mut stranger = raw_common::Raw::open(address).await;
    let identity = Client::new().identity;
    let version = disvoice_protocol::PROTOCOL_VERSION;
    stranger.auth(&identity, "stranger", version).await;
    let ServerMessage::Error { error, .. } = stranger.error().await else {
        unreachable!()
    };
    assert_eq!(error, ErrorCode::PasswordRequired);
    let open = json!({"type": "set_server_password", "password": null});
    assert_eq!(ask(&mut setup.one, open).await.0, Ok(()));
    let state = setup.newcomer().await;
    let seen = state.channels.iter().find(|seen| seen.id == channel);
    assert!(seen.unwrap().category_id.is_some());
    setup.server.shutdown().await;
}
