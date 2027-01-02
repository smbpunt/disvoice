//! Configuration, files, GIFs and storage, profile, conversations.

use disvoice_protocol::{ClientMessage as M, *};

use super::Examples;
use super::shared::*;

pub fn examples() -> Examples<M> {
    let mut all = config();
    all.extend(uploads());
    all.extend(gifs());
    all.extend(storage());
    all.extend(profile());
    all.extend(conversations());
    all.extend(people());
    all
}

fn config() -> Examples<M> {
    let toml = || ConfigText::new("config_version = 3\nname = \"Chez nous\"\n").unwrap();
    let base_revision = ConfigRevision::from_bytes([0xe5; 32]);
    let apply = |deletions| {
        ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml: toml(),
            base_revision,
            deletions,
        })
    };
    vec![
        ("", ClientMessage::Config(ConfigRequest::GetConfig)),
        (
            "",
            ClientMessage::Config(ConfigRequest::PlanConfig {
                toml: toml(),
                base_revision,
            }),
        ),
        ("deletions refused", apply(DeletionPolicy::Refuse)),
        ("deletions allowed", apply(DeletionPolicy::Allow)),
    ]
}

fn uploads() -> Examples<M> {
    let begin = |target, content| {
        let file = UploadSpec {
            name: text("photo de vacances.png"),
            size: int(123_456),
            content,
        };
        let upload = BeginUpload::new(target, file).unwrap();
        ClientMessage::Files(FileRequest::BeginUpload(upload))
    };
    let image = |format| UploadContent::Image {
        format,
        width: int(1_920),
        height: int(1_080),
        thumbnail_size: int(2_345),
    };
    let avatar = |format| UploadContent::Avatar {
        format,
        side: int(256),
    };
    let background = |format| UploadContent::Background {
        format,
        dimensions: BackgroundDimensions::new(1_920, 1_080).unwrap(),
    };
    let channel = UploadTarget::Channel { channel_id: id(4) };
    vec![
        ("file", begin(channel, UploadContent::File)),
        ("png", begin(channel, image(ImageFormat::Png))),
        ("jpeg", begin(channel, image(ImageFormat::Jpeg))),
        ("webp", begin(channel, image(ImageFormat::Webp))),
        (
            "gif for the library",
            begin(UploadTarget::GifLibrary, image(ImageFormat::Gif)),
        ),
        (
            "png avatar",
            begin(UploadTarget::Avatar, avatar(AvatarFormat::Png)),
        ),
        (
            "jpeg avatar",
            begin(UploadTarget::Avatar, avatar(AvatarFormat::Jpeg)),
        ),
        (
            "webp picture of the server",
            begin(UploadTarget::ServerPhoto, avatar(AvatarFormat::Webp)),
        ),
        (
            "png background",
            begin(
                UploadTarget::ThemeBackground,
                background(BackgroundFormat::Png),
            ),
        ),
        (
            "jpeg background",
            begin(
                UploadTarget::ThemeBackground,
                background(BackgroundFormat::Jpeg),
            ),
        ),
        (
            "",
            ClientMessage::Files(FileRequest::CancelUpload { upload_id: id(31) }),
        ),
    ]
}

fn gifs() -> Examples<M> {
    let fetch = |query: Option<&str>, cursor: Option<&str>| {
        ClientMessage::Files(FileRequest::FetchGifs(FetchGifs {
            query: query.map(text),
            cursor: cursor.map(text),
        }))
    };
    let send = |reply_to| {
        ClientMessage::Files(FileRequest::SendGif(SendGif {
            channel_id: id(4),
            gif_id: text("g12"),
            reply_to,
        }))
    };
    let library = |state| ClientMessage::Files(FileRequest::SetGifLibrary { state });
    vec![
        ("first page", fetch(None, None)),
        ("next page of a search", fetch(Some("chat"), Some("c34"))),
        ("alone", send(None)),
        ("in reply", send(Some(id(88)))),
        (
            "",
            ClientMessage::Files(FileRequest::ImportGif(ImportGif {
                upload_id: id(31),
                name: text("chat qui tombe"),
            })),
        ),
        (
            "",
            ClientMessage::Files(FileRequest::RenameGif(RenameGif {
                gif_id: text("g12"),
                name: text("chat qui saute"),
            })),
        ),
        (
            "",
            ClientMessage::Files(FileRequest::RemoveGif {
                gif_id: text("g12"),
            }),
        ),
        ("enabled", library(GifLibraryState::Enabled)),
        ("disabled", library(GifLibraryState::Disabled)),
    ]
}

fn storage() -> Examples<M> {
    let limits = |limits| ClientMessage::Files(FileRequest::SetStorageLimits(limits));
    let apply = |target, deletions| {
        ClientMessage::Files(FileRequest::ApplyCleanup(ApplyCleanup {
            target,
            deletions,
        }))
    };
    let plan = |target| ClientMessage::Files(FileRequest::PlanCleanup { target });
    let channel_id = id(4);
    vec![
        (
            "every setting",
            limits(StorageLimitsEdit {
                max_file_bytes: Edit::To(int(20 * 1_048_576)),
                total_quota_bytes: Edit::To(Some(int(9_000_000_000))),
                member_quota_bytes: Edit::To(Some(int(500_000_000))),
                alert_percent: Edit::To(int(90)),
            }),
        ),
        (
            "no quota, the rest unchanged",
            limits(StorageLimitsEdit {
                max_file_bytes: Edit::Unchanged,
                total_quota_bytes: Edit::To(None),
                member_quota_bytes: Edit::To(None),
                alert_percent: Edit::Unchanged,
            }),
        ),
        ("nothing", limits(StorageLimitsEdit::default())),
        ("", ClientMessage::Files(FileRequest::FetchStorage)),
        (
            "messages of a channel",
            plan(CleanupTarget::ChannelMessages { channel_id }),
        ),
        (
            "files of a channel",
            plan(CleanupTarget::ChannelFiles { channel_id }),
        ),
        (
            "old files",
            plan(CleanupTarget::FilesOlderThan { days: int(30) }),
        ),
        ("one file", plan(CleanupTarget::File { file_id: id(41) })),
        (
            "old direct messages",
            plan(CleanupTarget::DirectMessagesOlderThan { days: int(365) }),
        ),
        (
            "shorter retention",
            plan(CleanupTarget::Retention {
                channel_id,
                keep_files: Retention::Days7,
                keep_messages: Retention::Forever,
            }),
        ),
        (
            "messages of a channel",
            apply(
                CleanupAction::ChannelMessages { channel_id },
                DeletionPolicy::Allow,
            ),
        ),
        (
            "files of a channel",
            apply(
                CleanupAction::ChannelFiles { channel_id },
                DeletionPolicy::Refuse,
            ),
        ),
        (
            "old files",
            apply(
                CleanupAction::FilesOlderThan { days: int(30) },
                DeletionPolicy::Allow,
            ),
        ),
        (
            "one file",
            apply(
                CleanupAction::File { file_id: id(41) },
                DeletionPolicy::Allow,
            ),
        ),
        (
            "old direct messages",
            apply(
                CleanupAction::DirectMessagesOlderThan { days: int(365) },
                DeletionPolicy::Allow,
            ),
        ),
    ]
}

fn profile() -> Examples<M> {
    let profile = ClientMessage::Profile;
    let sites = [
        [
            LinkSite::Github,
            LinkSite::Gitlab,
            LinkSite::Twitch,
            LinkSite::Youtube,
            LinkSite::X,
        ],
        [
            LinkSite::Bluesky,
            LinkSite::Instagram,
            LinkSite::Tiktok,
            LinkSite::Steam,
            LinkSite::Reddit,
        ],
    ];
    let link = |site| ProfileLink {
        site,
        handle: text("camille.exemple"),
    };
    let links = |sites: &[LinkSite]| {
        let links = sites.iter().map(|site| link(*site)).collect();
        profile(ProfileRequest::SetLinks {
            links: ProfileLinks::new(links).unwrap(),
        })
    };
    let user_id = id(7);
    vec![
        (
            "",
            profile(ProfileRequest::SetNickname {
                user_id,
                nickname: text("camille"),
            }),
        ),
        (
            "",
            profile(ProfileRequest::SetStatus {
                status: Status::DoNotDisturb,
            }),
        ),
        (
            "written",
            profile(ProfileRequest::SetTagline {
                tagline: Some(text("de retour lundi")),
            }),
        ),
        (
            "removed",
            profile(ProfileRequest::SetTagline { tagline: None }),
        ),
        ("none", links(&[])),
        ("first sites", links(&sites[0])),
        ("other sites", links(&sites[1])),
        ("", profile(ProfileRequest::ClearTagline { user_id })),
        (
            "",
            profile(ProfileRequest::RemoveLink {
                user_id,
                link: link(LinkSite::Linkedin),
            }),
        ),
        ("", profile(ProfileRequest::SetAvatar { upload_id: id(31) })),
        ("", profile(ProfileRequest::RemoveAvatar { user_id })),
        ("", profile(ProfileRequest::FetchProfile { user_id })),
    ]
}

fn conversations() -> Examples<M> {
    let direct = ClientMessage::Direct;
    let group = |name: Option<&str>| {
        direct(DirectRequest::CreateGroup {
            user_ids: list(ids(&[7, 8])),
            name: name.map(text),
        })
    };
    let rename = |name: Option<&str>| {
        direct(DirectRequest::RenameConversation {
            channel_id: id(50),
            name: name.map(text),
        })
    };
    let fetch = |before| direct(DirectRequest::FetchConversations { before });
    let (channel_id, user_id) = (id(50), id(8));
    vec![
        ("", direct(DirectRequest::OpenDirect { user_id })),
        ("without name", group(None)),
        ("named", group(Some("Le raid"))),
        (
            "",
            direct(DirectRequest::AddParticipant {
                channel_id,
                user_id,
            }),
        ),
        (
            "",
            direct(DirectRequest::RemoveParticipant {
                channel_id,
                user_id,
            }),
        ),
        ("named", rename(Some("Le raid"))),
        ("name removed", rename(None)),
        ("", direct(DirectRequest::LeaveConversation { channel_id })),
        ("", direct(DirectRequest::HideConversation { channel_id })),
        ("first page", fetch(None)),
        (
            "next page",
            fetch(Some(ConversationCursor {
                activity_at: later(0),
                channel_id,
            })),
        ),
        ("", direct(DirectRequest::Typing { channel_id })),
    ]
}

fn people() -> Examples<M> {
    let direct = ClientMessage::Direct;
    let policy = |policy| direct(DirectRequest::SetDirectPolicy { policy });
    let user_id = id(8);
    vec![
        ("", direct(DirectRequest::BlockUser { user_id })),
        ("", direct(DirectRequest::UnblockUser { user_id })),
        ("", direct(DirectRequest::FetchBlocked)),
        ("everyone", policy(DirectPolicy::Everyone)),
        ("nobody", policy(DirectPolicy::Nobody)),
        (
            "",
            direct(DirectRequest::SearchMembers { query: text("cam") }),
        ),
        (
            "",
            direct(DirectRequest::SetServerPhoto { upload_id: id(31) }),
        ),
        ("", direct(DirectRequest::RemoveServerPhoto)),
    ]
}
