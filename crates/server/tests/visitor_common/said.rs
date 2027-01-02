//! What each message of the server says of somebody. Every variant is written
//! here, without any catch-all: a new one does not compile until it is said
//! what it tells of the members (F602).

use disvoice_protocol::{
    AccessSubject, AvatarId, Ban, ChatMessage, ConfigEvent, ConversationChange, ConversationParts,
    DirectEvent, LinkPreviewEvent, MemberEvent, MentionSet, MentionSpans, Nickname, OfflineMember,
    OnlineUser, Participant, PlaybackEntry, PlaybackEvent, PlaybackQueueChange, PriorityEvent,
    Profile, ProfileEvent, QuotedContent, Reply, RoleEvent, ServerMessage, ServerSnapshot,
    SettingsEvent, Standing, Status, TextContent, ThemeEvent, TrackSource, UserId, VideoEvent,
};

/// One thing learnt of somebody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Facet {
    /// Their number, and that they exist.
    Id,
    Name,
    Picture,
    /// The one role that their messages show.
    ShownRole,
    /// All their roles, or what protects them.
    Roles,
    /// They are there, "online", whatever their status.
    There,
    /// Their real status: away, or do not disturb.
    Status,
    /// That they are gone.
    Gone,
    /// Their card.
    Card,
    /// That they are not there, and since when.
    Offline,
    /// Their ban.
    Ban,
}

/// All that a message says of the members.
#[derive(Debug, Default)]
pub struct Said {
    pub of: Vec<(UserId, Facet)>,
    /// How many members there are.
    pub counts_members: bool,
}

impl Said {
    fn id(mut self, user: UserId) -> Self {
        self.of.push((user, Facet::Id));
        self
    }

    fn facet(mut self, user: UserId, facet: Facet) -> Self {
        self.of.push((user, facet));
        self.id(user)
    }

    fn name(self, user: UserId, nickname: &Nickname, avatar: Option<&AvatarId>) -> Self {
        assert!(!nickname.as_str().is_empty());
        let said = self.facet(user, Facet::Name);
        match avatar {
            Some(_) => said.facet(user, Facet::Picture),
            None => said,
        }
    }

    fn standing(self, user: UserId, standing: &Standing) -> Self {
        let roles = standing.roles.as_slice().len();
        let whole = roles > 1 || !standing.protections.as_slice().is_empty();
        let facet = if whole {
            Facet::Roles
        } else {
            Facet::ShownRole
        };
        self.facet(user, facet)
    }

    fn status(self, user: UserId, status: Status) -> Self {
        let facet = match status {
            Status::Online => Facet::There,
            Status::Away | Status::DoNotDisturb | Status::Invisible | Status::Unknown => {
                Facet::Status
            }
        };
        self.facet(user, facet)
    }

    fn online(self, user: &OnlineUser) -> Self {
        let id = user.user_id;
        self.name(id, &user.nickname, user.avatar.as_ref())
            .standing(id, &user.standing)
            .status(id, user.status)
    }

    fn message(self, message: &ChatMessage) -> Self {
        let author = message.author_id;
        let (nickname, avatar) = (&message.author_nickname, message.author_avatar.as_ref());
        let mut said = self
            .name(author, nickname, avatar)
            .facet(author, Facet::ShownRole);
        if let MentionSet::Users { users } = &message.mentions {
            said = users.as_slice().iter().copied().fold(said, Self::id);
        }
        let said = said.spans(message.content.as_text().map(TextContent::mention_spans));
        match &message.reply {
            Some(Reply::Available {
                author_id,
                author_nickname,
                content,
                ..
            }) => {
                let said = said.name(*author_id, author_nickname, None);
                match content {
                    QuotedContent::Text(quoted) => said.spans(Some(quoted.mention_spans())),
                    QuotedContent::Playback(_) | QuotedContent::Unknown => said,
                }
            }
            Some(Reply::Unavailable) | None => said,
        }
    }

    /// Those whom the text names.
    fn spans(self, spans: Option<&MentionSpans>) -> Self {
        let spans = spans.iter().flat_map(|spans| spans.as_slice());
        spans.fold(self, |said, span| {
            said.name(span.user_id, &span.nickname, None)
        })
    }

    fn messages(self, messages: &[ChatMessage]) -> Self {
        messages.iter().fold(self, Self::message)
    }

    fn entry(self, entry: &PlaybackEntry) -> Self {
        let requester = &entry.requester;
        self.name(requester.user_id, &requester.nickname, None)
    }

    fn participant(self, participant: &Participant) -> Self {
        let avatar = participant.avatar.as_ref();
        self.name(participant.user_id, &participant.nickname, avatar)
    }

    fn conversation(self, parts: &ConversationParts) -> Self {
        let people = parts.participants.as_slice().iter();
        let said = people.fold(self, Self::participant);
        let said = parts.manager.into_iter().fold(said, Self::id);
        parts.last_message.iter().fold(said, Self::message)
    }

    fn offline(self, member: &OfflineMember) -> Self {
        let id = member.user_id;
        self.name(id, &member.nickname, member.avatar.as_ref())
            .standing(id, &member.standing)
            .facet(id, Facet::Offline)
    }

    fn ban(self, ban: &Ban) -> Self {
        match &ban.member {
            Some(member) => self
                .name(member.user_id, &member.nickname, member.avatar.as_ref())
                .facet(member.user_id, Facet::Ban),
            None => self,
        }
    }

    fn profile(self, profile: &Profile) -> Self {
        let id = profile.user_id;
        let said = self
            .name(id, &profile.nickname, profile.avatar.as_ref())
            .standing(id, &profile.standing)
            .facet(id, Facet::Card);
        match profile.status {
            Some(status) => said.status(id, status),
            None => said,
        }
    }

    fn state(self, server: &ServerSnapshot) -> Self {
        let mut said = server.users.iter().fold(self, Self::online);
        said.counts_members |= server.member_count.is_some();
        let voice = server.voice_states.iter().map(|state| state.user_id);
        let shares = server.shares.iter().map(|share| share.user_id);
        let webcams = server.webcams.iter().map(|webcam| webcam.user_id);
        let peers = server.direct_peers.as_slice().iter();
        let peers = peers.map(|peer| peer.user_id);
        let ids = voice.chain(shares).chain(webcams).chain(peers);
        let said = ids.fold(said, Self::id);
        let playbacks = server.playbacks.iter();
        playbacks.fold(said, |said, playback| said.entry(&playback.current.entry))
    }
}

/// What this message says of the members.
pub fn said_in(message: &ServerMessage) -> Said {
    let said = Said::default();
    match message {
        ServerMessage::Welcome(welcome) => {
            let blocked = welcome.blocked.as_slice().iter().copied();
            blocked.fold(said.state(&welcome.server), Said::id)
        }
        ServerMessage::ViewRefreshed { server } => said.state(server),
        ServerMessage::UserConnected { user } => said.online(user),
        ServerMessage::UserDisconnected { user_id } => said.facet(*user_id, Facet::Gone),
        ServerMessage::VoiceJoined { user_id, .. }
        | ServerMessage::VoiceLeft { user_id, .. }
        | ServerMessage::SelfVoiceChanged { user_id, .. }
        | ServerMessage::SpeechRightChanged { user_id, .. }
        | ServerMessage::SpeakingChanged { user_id, .. }
        | ServerMessage::ServerMuteChanged { user_id, .. }
        | ServerMessage::ShareStopped { user_id, .. }
        | ServerMessage::ReactionChanged { user_id, .. } => said.id(*user_id),
        ServerMessage::VoiceTrack { source, .. } => match source {
            TrackSource::Member { user_id } => said.id(*user_id),
            TrackSource::Music | TrackSource::Unknown => said,
        },
        ServerMessage::ShareStarted { share } => said.id(share.user_id),
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } => {
            said.message(message)
        }
        ServerMessage::History(history) => said.messages(&history.messages),
        ServerMessage::Pins { messages, .. } | ServerMessage::SearchResults { messages, .. } => {
            said.messages(messages)
        }
        ServerMessage::Reactors { users, .. } => users.iter().fold(said, |said, user| {
            said.name(user.user_id, &user.nickname, None)
        }),
        // The largest messages, with their authors: for the admins (F257).
        ServerMessage::Storage(_) => panic!("never for a visitor"),
        ServerMessage::Hello { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs(_)
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::CleanupPlan(_)
        | ServerMessage::CleanupApplied(_)
        | ServerMessage::HistoryReset { .. }
        | ServerMessage::StorageAlert { .. } => said,
        ServerMessage::Config(event) => match event {
            // The whole file, its bans included: for the admins (F87).
            ConfigEvent::Config { .. }
            | ConfigEvent::ConfigPlan { .. }
            | ConfigEvent::ConfigApplied { .. } => panic!("never for a visitor"),
        },
        ServerMessage::Profile(event) => in_profile(said, event),
        ServerMessage::Direct(event) => in_direct(said, event),
        ServerMessage::LinkPreview(event) => match event {
            LinkPreviewEvent::LinkPreviewAdded { .. }
            | LinkPreviewEvent::LinkPreviewRemoved { .. }
            | LinkPreviewEvent::LinkPreviewModerated { .. }
            | LinkPreviewEvent::LinkPreviewSettings(_) => said,
        },
        ServerMessage::Priority(event) => match event {
            PriorityEvent::PrioritySpeakerChanged { user_id, .. } => said.id(*user_id),
            PriorityEvent::PriorityAttenuationChanged { .. } => said,
        },
        ServerMessage::Video(event) => in_video(said, event),
        ServerMessage::Theme(event) => match event {
            ThemeEvent::ServerTheme { .. } | ThemeEvent::ServerThemeChanged { .. } => said,
        },
        ServerMessage::Playback(event) => in_playback(said, event),
        ServerMessage::Members(event) => match event {
            MemberEvent::OfflineMembers { members, .. } => {
                members.as_slice().iter().fold(said, Said::offline)
            }
            MemberEvent::Bans { bans, .. } => bans.as_slice().iter().fold(said, Said::ban),
            MemberEvent::MembersChanged => said,
        },
        ServerMessage::Roles(event) => match event {
            RoleEvent::RolesChanged { .. } => said,
            RoleEvent::MemberRolesChanged { members } => {
                let members = members.as_slice().iter();
                members.fold(said, |said, member| {
                    said.standing(member.user_id, &member.standing)
                })
            }
        },
        ServerMessage::Settings(event) => match event {
            SettingsEvent::AccessExplained { subject, .. } => match subject {
                AccessSubject::Member { user_id } => said.id(*user_id),
                AccessSubject::Role { .. } => said,
            },
            SettingsEvent::Settings { .. } | SettingsEvent::SettingsChanged => said,
        },
    }
}

fn in_profile(mut said: Said, event: &ProfileEvent) -> Said {
    match event {
        ProfileEvent::NicknameChanged { user_id, nickname } => said.name(*user_id, nickname, None),
        ProfileEvent::StatusChanged { user_id, status } => said.status(*user_id, *status),
        ProfileEvent::ProfileChanged { user_id } => said.facet(*user_id, Facet::Card),
        ProfileEvent::AvatarChanged { user_id, .. } => said.facet(*user_id, Facet::Picture),
        ProfileEvent::Profile { profile, .. } => said.profile(profile),
        ProfileEvent::MemberCountChanged { .. } => {
            said.counts_members = true;
            said
        }
        ProfileEvent::ProfileModerated { .. } | ProfileEvent::ProfileFeaturesChanged { .. } => said,
    }
}

fn in_direct(said: Said, event: &DirectEvent) -> Said {
    match event {
        DirectEvent::Conversation { conversation, .. }
        | DirectEvent::ConversationOpened { conversation } => {
            said.conversation(conversation.parts())
        }
        DirectEvent::Conversations { conversations, .. } => {
            let conversations = conversations.as_slice().iter();
            conversations.fold(said, |said, place| said.conversation(place.parts()))
        }
        DirectEvent::ConversationUpdated(update) => {
            let parts = update.parts();
            let people = parts.participants.as_slice().iter();
            let said = people.fold(said, Said::participant);
            let said = parts.manager.into_iter().fold(said, Said::id);
            match parts.change {
                ConversationChange::Joined { user_id }
                | ConversationChange::Left { user_id }
                | ConversationChange::Removed { user_id } => said.id(user_id),
                ConversationChange::Renamed
                | ConversationChange::ManagerChanged
                | ConversationChange::StateChanged
                | ConversationChange::Unknown => said,
            }
        }
        DirectEvent::Typing { user_id, .. } | DirectEvent::ReadReceipt { user_id, .. } => {
            said.id(*user_id)
        }
        DirectEvent::BlockedUsers { users, .. } => {
            users.as_slice().iter().fold(said, |said, user| {
                said.name(user.user_id, &user.nickname, user.avatar.as_ref())
            })
        }
        DirectEvent::Members { members, .. } => {
            members.as_slice().iter().fold(said, |said, member| {
                said.name(member.user_id, &member.nickname, member.avatar.as_ref())
            })
        }
        DirectEvent::ConversationClosed { .. }
        | DirectEvent::ServerPhotoChanged { .. }
        | DirectEvent::ServerFeaturesChanged { .. } => said,
    }
}

fn in_video(said: Said, event: &VideoEvent) -> Said {
    match event {
        VideoEvent::ShareUpdated { share } => said.id(share.user_id),
        VideoEvent::WebcamStarted { user_id, .. } | VideoEvent::WebcamStopped { user_id, .. } => {
            said.id(*user_id)
        }
        VideoEvent::ShareWatchers { user_id, watchers } => {
            watchers.iter().copied().fold(said.id(*user_id), Said::id)
        }
        VideoEvent::VideoVersionsWanted { .. }
        | VideoEvent::VideoViewsServed { .. }
        | VideoEvent::VideoLimitsChanged { .. } => said,
    }
}

fn in_playback(said: Said, event: &PlaybackEvent) -> Said {
    match event {
        PlaybackEvent::PlaybackChanged { current, .. } => current
            .iter()
            .fold(said, |said, current| said.entry(&current.entry)),
        PlaybackEvent::PlaybackQueueChanged { change, .. } => match change {
            PlaybackQueueChange::Replaced { entries } | PlaybackQueueChange::Added { entries } => {
                entries.as_slice().iter().fold(said, Said::entry)
            }
            PlaybackQueueChange::Removed { .. }
            | PlaybackQueueChange::Moved { .. }
            | PlaybackQueueChange::Unknown => said,
        },
        PlaybackEvent::PlaybackStopped { .. }
        | PlaybackEvent::PlaybackQueued { .. }
        | PlaybackEvent::PlaybackFailed { .. }
        | PlaybackEvent::PlaybackSearchResults { .. }
        | PlaybackEvent::PlaybackStatus { .. } => said,
    }
}
