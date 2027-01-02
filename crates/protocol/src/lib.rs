//! Disvoice protocol: WebSocket messages (JSON tagged by a `type` field),
//! shared types validated at construction and common constants.
//!
//! This crate does no I/O: it only describes what flows between the client
//! and the server. The full description of the protocol is in
//! `docs/PROTOCOL.md`.

#![warn(missing_docs)]

mod auth;
pub mod companion;
mod constants;
mod error;
pub mod h264;
mod known;
mod messages;
mod received;
mod requested;
#[cfg(test)]
mod sources;
mod types;

pub use auth::{AUTH_DOMAIN, auth_payload, is_accepted_version};
pub use constants::*;
pub use error::{ErrorCode, ValidationError};
pub use known::{UnknownValue, only_known};
pub use messages::auth::AuthRequest;
pub use messages::client::ClientMessage;
pub use messages::config_events::ConfigEvent;
pub use messages::config_requests::ConfigRequest;
pub use messages::direct_events::DirectEvent;
pub use messages::direct_requests::DirectRequest;
pub use messages::edits::{Edit, LinkPreviewSettingsEdit, StorageLimitsEdit, VideoLimitsEdit};
pub use messages::file_requests::FileRequest;
pub use messages::frame::ClientFrame;
pub use messages::gifs::{FetchGifs, GifPage, ImportGif, RenameGif, SendGif};
pub use messages::history::History;
pub use messages::link_preview::{LinkPreviewEvent, LinkPreviewRequest, LinkPreviewSettings};
pub use messages::members::{MemberEvent, MemberRequest};
pub use messages::playback_events::{CompanionState, PlaybackEvent};
pub use messages::playback_requests::PlaybackRequest;
pub use messages::priority::{PriorityEvent, PriorityRequest};
pub use messages::profile_events::ProfileEvent;
pub use messages::profile_requests::ProfileRequest;
pub use messages::roles::{RoleEvent, RoleRequest};
pub use messages::server::ServerMessage;
pub use messages::settings::{SettingsEvent, SettingsRequest};
pub use messages::storage::{ApplyCleanup, BeginUpload, CleanupReport, StorageReport};
pub use messages::theme::{ThemeEvent, ThemeRequest};
pub use messages::video::{VideoEvent, VideoRequest};
pub use messages::welcome::Welcome;
pub use received::{CompanionOrder, Malformed, MessageReader};
pub use requested::{Unreadable, UnreadableFrame, read_client_frame};
pub use types::avatar::{
    AvatarFormat, AvatarId, AvatarIdRule, AvatarPixels, AvatarPixelsRule, AvatarSize,
    AvatarSizeRule,
};
pub use types::binary::{
    AdminToken, Challenge, ConfigRevision, ImpactId, PublicKey, Signature, ThemeId,
};
pub use types::bounded::{BoundedInt, RangeRule};
pub use types::chat::{
    HistoryAnchor, MessageReaction, OwnReaction, PinState, PinnedMessages, PinnedMessagesRule,
    ReactionChange, ReactionCount, Reactor, Reply, SearchScope,
};
pub use types::config::{
    ChangeAction, ChangeSummary, ChangeSummaryRule, ConfigChange, ConfigText, DeletionPolicy,
};
pub use types::content::{MessageContent, OutgoingContent, QuotedContent, QuotedText, TextContent};
pub use types::direct::{
    Conversation, ConversationChange, ConversationCursor, ConversationKind, ConversationList,
    ConversationListRule, ConversationName, ConversationNameRule, ConversationParts,
    ConversationState, ConversationUpdate, ConversationUpdateParts, Participant, Participants,
    ParticipantsRule,
};
pub use types::direct_members::{
    BlockedIds, BlockedIdsRule, BlockedUser, BlockedUsers, BlockedUsersRule, DirectAvailability,
    DirectPeer, DirectPeers, DirectPeersRule, DirectPolicy, DirectStorage, GroupInvitees,
    GroupInviteesRule, MemberMatch, MemberMatches, MemberMatchesRule, MemberQuery, MemberQueryRule,
    PeerMessages, PeerMessagesRule, ServerFeatures,
};
pub use types::emoji::Emoji;
pub use types::explain::{
    AccessAnswer, AccessGrant, AccessLack, AccessSubject, ExplainedAction, ExplainedActions,
    ExplainedActionsRule,
};
pub use types::files::{
    Attachment, FileKind, FileLimits, FileName, FileNameRule, FileSize, FileSizeRule, ImageFormat,
    MaxFileSize, MaxFileSizeRule, PixelSize, PixelSizeRule, ThumbnailSize, ThumbnailSizeRule,
};
pub use types::gifs::{
    GifCursor, GifCursorRule, GifId, GifIdRule, GifItem, GifLibraryState, GifName,
};
pub use types::ids::{
    CategoryId, CategoryMarker, ChannelId, ChannelMarker, FileId, FileMarker, Id, MessageId,
    MessageMarker, RoleId, RoleMarker, UploadId, UploadMarker, UserId, UserMarker,
};
pub use types::impact::{
    Impact, ImpactKind, KeepChange, KeepChanges, KeepChangesRule, Kept, ViewChange, ViewChanges,
    ViewChangesRule,
};
pub use types::link_preview::{
    LinkPreview, PreviewContent, PreviewPicture, PreviewPictureId, PreviewPictureIdRule,
    PreviewPixels, PreviewPixelsRule,
};
pub use types::lists::{BoundedList, ListRule};
pub use types::members::{
    Ban, BanCursor, BanPage, BanPageRule, BannedMember, MemberFilter, OfflineCursor, OfflineMember,
    OfflineMembers, OfflineMembersRule,
};
pub use types::mention::{MentionSet, MentionedUsers};
pub use types::model::{
    CategoryInfo, ChannelFormatting, ChannelInfo, ChannelKind, ChannelType, ChatMessage,
    DisconnectReason, HistoryMode, HistoryState, OnlineUser, ServerAccess, ServerSnapshot,
    SpeakingState, UnreadCount, VoiceState,
};
pub use types::opus::opus_duration;
pub use types::playback::{
    ChannelPlayback, CurrentPlayback, PlaybackClock, PlaybackDuration, PlaybackDurationRule,
    PlaybackEntry, PlaybackEntryId, PlaybackEntryMarker, PlaybackHold, PlaybackMedia,
    PlaybackPosition, PlaybackPositionRule, PlaybackRequester, PlaybackSpeed, PlaybackState,
    RetryDelay, RetryDelayRule,
};
pub use types::playback_control::{
    PlaybackAction, PlaybackFailure, PlaybackReport, PlaybackResult, PlaybackResults,
    PlaybackResultsRule, PlaybackSearch, PlaybackSearchRule, PlaybackStopReason, PlaybackTarget,
};
pub use types::playback_note::{EntryNote, PlaybackNote, PlaybackOutcome, PlaylistNote};
pub use types::playback_queue::{
    PlaybackCount, PlaybackCountRule, PlaybackPage, PlaybackPageRule, PlaybackQueue,
    PlaybackQueueChange, PlaybackQueueRule, QueuePlace, QueuePlaceRule, RemovedEntries,
    RemovedEntriesRule,
};
pub use types::preview_address::{PreviewAddress, PreviewUrl};
pub use types::preview_host::{PreviewDomain, PreviewDomains, PreviewDomainsRule, PreviewHost};
pub use types::preview_text::{
    PreviewDescription, PreviewDescriptionRule, PreviewLabel, PreviewLabelRule, PreviewTitle,
    PreviewTitleRule, is_preview_mark, is_refused_in_preview,
};
pub use types::priority::{PriorityAttenuation, PriorityState};
pub use types::profile::{
    FeatureState, LinkHandle, LinkHandleRule, LinkSite, MemberCount, MemberCountRule, Profile,
    ProfileFeatures, ProfileLink, ProfileLinks, ProfileModeration, Status, Tagline, TaglineRule,
};
pub use types::roles::{
    Access, ChangedMembers, ChangedMembersRule, HeldRoles, HeldRolesRule, MemberStanding,
    Protection, Protections, ProtectionsRule, RightState, RoleColor, RoleIds, RoleIdsRule,
    RoleInfo, RoleKind, RoleList, RoleListRule, RoleName, RoleNameKey, RoleNameRule, RoleSettings,
    RoleSettingsList, RoleSettingsRule, RolesView, ServerRight, ServerRights, ServerRightsRule,
    Standing,
};
pub use types::settings::{
    ActionSetting, ActionSettings, ActionSettingsRule, ChannelAction, ChannelActions, Followed,
    OwnSettings, OwnSettingsRule, ScopeSettings, Setting, SettingExceptions, SettingKey,
    SettingState, SettingValue, SettingsScope,
};
pub use types::share::{
    ShareAudio, ShareEnd, ShareInfo, ShareSource, ShareStopReason, VideoBitrate,
};
pub use types::spans::{
    MentionSpan, MentionSpans, SpanLength, SpanLengthRule, SpanStart, SpanStartRule,
};
pub use types::storage::{
    AlertPercent, AlertPercentRule, ChannelStorage, CleanupAction, CleanupCount, CleanupTarget,
    Days, DaysRule, NearLimit, Percent, PercentRule, QuotaBytes, QuotaRule, QuotaScope,
    QuotaSource, Retention, StorageAlert, StorageLimits, StoredFile,
};
pub use types::text::{
    Alphabet, BoundedText, CategoryName, ChannelName, Edges, IceCandidateLine, IceCandidateRule,
    Lines, MediaId, MediaIdRule, MessageBody, MessageBodyRule, NameRule, Nickname, NicknameKey,
    NicknameRule, PasswordRule, SdpRule, SearchQuery, SearchQueryRule, ServerName, ServerPassword,
    SessionDescription, TextRule,
};
pub use types::theme::{
    BackgroundDimensions, BackgroundFormat, BackgroundPixels, BackgroundPixelsRule, BackgroundSize,
    BackgroundSizeRule, ServerTheme, ThemeBackground, ThemeValues,
};
pub use types::token::FileToken;
pub use types::tracks::{
    OfferSession, OfferedTrack, OfferedTracks, OfferedTracksRule, TrackRole, TrackSource,
};
pub use types::upload::{
    AttachmentIds, FileIds, UploadContent, UploadIds, UploadSpec, UploadTarget,
};
pub use types::values::{
    BanDuration, BanExpiry, BanSeconds, Bitrate, Position, RequestId, Timestamp,
};
pub use types::video::{
    FrameRate, ShareDefinition, VideoDefinition, VideoKind, VideoLimits, VideoVersion,
    WebcamBitrate, WebcamBitrateRule, WebcamDefinition, WebcamInfo, WebcamsPerChannel,
    WebcamsPerChannelRule,
};
pub use types::views::{
    ServedView, ServedViews, ServedViewsRule, VideoSlot, VideoSlotRule, VideoView, VideoViews,
    VideoViewsRule, ViewAudio, ViewMark, ViewVersion, WantedVersions, WantedVersionsRule,
};
pub use types::voice::{
    MediaSession, SelfVoice, ServerMute, SpeechRight, VoiceJoinReason, VoiceLeaveReason,
};
pub use types::youtube::{
    LinkRefusal, PlaylistId, PlaylistIdRule, VideoId, VideoIdRule, YoutubeLink,
};
