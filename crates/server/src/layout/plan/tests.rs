use super::*;
use disvoice_protocol::{
    ChannelAudience, ChannelFormatting, HistoryMode, PlaybackPolicy, SharePolicy,
};

fn category(id: u64, position: u32) -> CategoryInfo {
    CategoryInfo {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(format!("cat{id}")).unwrap(),
        position: Position(position),
    }
}

fn channel(id: u64, category: Option<u64>, position: u32) -> ChannelInfo {
    ChannelInfo {
        id: ChannelId::new(id).unwrap(),
        category_id: category.map(|id| CategoryId::new(id).unwrap()),
        name: ChannelName::new(format!("chan{id}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(position),
        history: HistoryMode::SinceJoin,
        audience: ChannelAudience::Everyone,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }
}

/// Outside any category: channel 1; category 1: channels 2, 3, 4; category 2: channel 5.
pub(super) fn layout() -> Layout {
    Layout {
        categories: vec![category(1, 0), category(2, 1)],
        channels: vec![
            channel(1, None, 0),
            channel(2, Some(1), 0),
            channel(3, Some(1), 1),
            channel(4, Some(1), 2),
            channel(5, Some(2), 0),
        ],
    }
}

pub(super) fn cat(id: u64) -> CategoryId {
    CategoryId::new(id).unwrap()
}

pub(super) fn chan(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn run(edit: LayoutEdit) -> Result<Vec<Step>, LayoutError> {
    plan(&layout(), edit, Bitrate::DEFAULT)
}

#[test]
fn insert_at_clamps_to_the_end() {
    assert_eq!(insert_at(vec![1, 2], 9, Position(0)), [9, 1, 2]);
    assert_eq!(insert_at(vec![1, 2], 9, Position(1)), [1, 9, 2]);
    assert_eq!(insert_at(vec![1, 2], 9, Position(99)), [1, 2, 9]);
}

#[test]
fn new_category_and_channel_go_last() {
    let name = CategoryName::new("Nouvelle").unwrap();
    let steps = run(LayoutEdit::CreateCategory { name: name.clone() }).unwrap();
    let position = Position(2);
    assert_eq!(steps, [Step::InsertCategory { name, position }]);
    let name = ChannelName::new("vocal").unwrap();
    let edit = LayoutEdit::CreateChannel {
        category_id: Some(cat(1)),
        name: name.clone(),
        channel_type: ChannelType::Voice,
    };
    let expected = Step::InsertChannel {
        category_id: Some(cat(1)),
        name,
        kind: ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            bitrate: Bitrate::DEFAULT,
            share: SharePolicy::Everyone,
            webcam: SharePolicy::Everyone,
        },
        position: Position(3),
    };
    assert_eq!(run(edit).unwrap(), [expected]);
}

#[test]
fn unknown_ids_are_not_found() {
    let name = ChannelName::new("x").unwrap();
    let unknown_category = LayoutEdit::CreateChannel {
        category_id: Some(cat(9)),
        name: name.clone(),
        channel_type: ChannelType::Text,
    };
    assert_eq!(run(unknown_category), Err(LayoutError::NotFound));
    let unknown_channel = LayoutEdit::RenameChannel {
        channel_id: chan(9),
        name,
    };
    assert_eq!(run(unknown_channel), Err(LayoutError::NotFound));
    let delete = LayoutEdit::DeleteCategory {
        category_id: cat(9),
    };
    assert_eq!(run(delete), Err(LayoutError::NotFound));
}

#[test]
fn moving_a_category_shifts_the_others() {
    let edit = LayoutEdit::MoveCategory {
        category_id: cat(2),
        position: Position(0),
    };
    let expected = vec![category(2, 0), category(1, 1)];
    assert_eq!(run(edit).unwrap(), [Step::SaveCategories(expected)]);
}

#[test]
fn moving_a_channel_within_its_category() {
    let edit = LayoutEdit::MoveChannel {
        channel_id: chan(4),
        category_id: Some(cat(1)),
        position: Position(0),
    };
    let expected = vec![
        channel(4, Some(1), 0),
        channel(2, Some(1), 1),
        channel(3, Some(1), 2),
    ];
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(expected)]);
}

#[test]
fn moving_a_channel_to_another_category_closes_the_gap() {
    let edit = LayoutEdit::MoveChannel {
        channel_id: chan(2),
        category_id: Some(cat(2)),
        position: Position(50),
    };
    let expected = vec![
        channel(2, Some(2), 1),
        channel(3, Some(1), 0),
        channel(4, Some(1), 1),
    ];
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(expected)]);
}

#[test]
fn deleting_a_category_moves_its_channels_out() {
    let steps = run(LayoutEdit::DeleteCategory {
        category_id: cat(1),
    })
    .unwrap();
    let orphans = vec![
        channel(2, None, 1),
        channel(3, None, 2),
        channel(4, None, 3),
    ];
    assert_eq!(
        steps,
        [
            Step::SaveChannels(orphans),
            Step::DeleteCategory(cat(1)),
            Step::SaveCategories(vec![category(2, 0)]),
        ]
    );
}

#[test]
fn deleting_a_channel_renumbers_its_siblings() {
    let steps = run(LayoutEdit::DeleteChannel {
        channel_id: chan(2),
    })
    .unwrap();
    let renumbered = vec![channel(3, Some(1), 0), channel(4, Some(1), 1)];
    assert_eq!(
        steps,
        [Step::DeleteChannel(chan(2)), Step::SaveChannels(renumbered)]
    );
}

#[test]
fn bitrate_applies_to_voice_channels_only() {
    let bitrate = Bitrate::from_kbps(96).unwrap();
    let edit = LayoutEdit::SetChannelBitrate {
        channel_id: chan(1),
        bitrate,
    };
    assert_eq!(run(edit), Err(LayoutError::NotVoice));
    let voice = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::Nobody,
        bitrate: Bitrate::DEFAULT,
        share: SharePolicy::Admins,
        webcam: SharePolicy::Nobody,
    };
    assert_eq!(
        with_bitrate(voice, bitrate),
        Ok(ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::Nobody,
            bitrate,
            share: SharePolicy::Admins,
            webcam: SharePolicy::Nobody,
        })
    );
    assert_eq!(
        disvoice_protocol::ErrorCode::from(LayoutError::NotVoice),
        disvoice_protocol::ErrorCode::InvalidState
    );
}

/// F119: the sharing right is set on a voice channel only, without
/// touching its bitrate.
#[test]
fn share_policy_applies_to_voice_channels_only() {
    let edit = LayoutEdit::SetChannelShare {
        channel_id: chan(1),
        share: SharePolicy::Nobody,
    };
    assert_eq!(run(edit), Err(LayoutError::NotVoice));
    let voice = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::Nobody,
        bitrate: Bitrate::from_kbps(96).unwrap(),
        share: SharePolicy::Everyone,
        webcam: SharePolicy::Admins,
    };
    assert_eq!(
        with_share(voice, SharePolicy::Nobody),
        Ok(ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::Nobody,
            bitrate: Bitrate::from_kbps(96).unwrap(),
            share: SharePolicy::Nobody,
            webcam: SharePolicy::Admins,
        })
    );
    assert_eq!(
        with_share(ChannelKind::Text, SharePolicy::Admins),
        Err(LayoutError::NotVoice)
    );
}

/// F541: the right to launch music and videos is set on a voice channel only,
/// without touching its bitrate nor its other rights.
#[test]
fn playback_right_applies_to_voice_channels_only() {
    let edit = LayoutEdit::SetChannelPlayback {
        channel_id: chan(1),
        playback: PlaybackPolicy::Nobody,
    };
    assert_eq!(run(edit), Err(LayoutError::NotVoice));
    let voice = |playback| ChannelKind::Voice {
        bitrate: Bitrate::from_kbps(96).unwrap(),
        share: SharePolicy::Admins,
        webcam: SharePolicy::Nobody,
        playback,
    };
    assert_eq!(
        with_playback(voice(PlaybackPolicy::Everyone), PlaybackPolicy::Admins),
        Ok(voice(PlaybackPolicy::Admins))
    );
}

/// F469: the right to send a webcam is set on a voice channel only, without
/// touching its bitrate nor its sharing right.
#[test]
fn webcam_right_applies_to_voice_channels_only() {
    let edit = LayoutEdit::SetChannelWebcam {
        channel_id: chan(1),
        webcam: SharePolicy::Nobody,
    };
    assert_eq!(run(edit), Err(LayoutError::NotVoice));
    let voice = |webcam| ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::Nobody,
        bitrate: Bitrate::from_kbps(96).unwrap(),
        share: SharePolicy::Admins,
        webcam,
    };
    assert_eq!(
        with_webcam(voice(SharePolicy::Everyone), SharePolicy::Nobody),
        Ok(voice(SharePolicy::Nobody))
    );
    assert_eq!(
        with_webcam(ChannelKind::Text, SharePolicy::Admins),
        Err(LayoutError::NotVoice)
    );
}

#[test]
fn history_and_audience_are_saved_on_the_channel() {
    let edit = LayoutEdit::SetChannelHistory {
        channel_id: chan(3),
        history: HistoryMode::Full,
    };
    let full = ChannelInfo {
        history: HistoryMode::Full,
        ..channel(3, Some(1), 1)
    };
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(vec![full])]);
    let edit = LayoutEdit::SetChannelAudience {
        channel_id: chan(3),
        audience: ChannelAudience::Admins,
    };
    let reserved = ChannelInfo {
        audience: ChannelAudience::Admins,
        ..channel(3, Some(1), 1)
    };
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(vec![reserved])]);
    let unknown = LayoutEdit::SetChannelAudience {
        channel_id: chan(9),
        audience: ChannelAudience::Admins,
    };
    assert_eq!(run(unknown), Err(LayoutError::NotFound));
}

#[test]
fn formatting_is_saved_on_the_channel() {
    let edit = LayoutEdit::SetChannelFormatting {
        channel_id: chan(3),
        formatting: ChannelFormatting::Disabled,
    };
    let plain = ChannelInfo {
        formatting: ChannelFormatting::Disabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
        ..channel(3, Some(1), 1)
    };
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(vec![plain])]);
    let unknown = LayoutEdit::SetChannelFormatting {
        channel_id: chan(9),
        formatting: ChannelFormatting::Disabled,
    };
    assert_eq!(run(unknown), Err(LayoutError::NotFound));
}

#[test]
fn the_file_setting_is_saved_on_the_channel() {
    let edit = LayoutEdit::SetChannelFiles {
        channel_id: chan(3),
        files: disvoice_protocol::FilePolicy::Nobody,
    };
    let closed = ChannelInfo {
        files: disvoice_protocol::FilePolicy::Nobody,
        ..channel(3, Some(1), 1)
    };
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(vec![closed])]);
    let unknown = LayoutEdit::SetChannelFiles {
        channel_id: chan(9),
        files: disvoice_protocol::FilePolicy::Admins,
    };
    assert_eq!(run(unknown), Err(LayoutError::NotFound));
}

#[test]
fn the_retention_is_saved_on_the_channel() {
    use disvoice_protocol::Retention;
    let edit = LayoutEdit::SetChannelRetention {
        channel_id: chan(3),
        keep_files: Retention::Days7,
        keep_messages: Retention::Days365,
    };
    let kept = ChannelInfo {
        keep_files: Retention::Days7,
        keep_messages: Retention::Days365,
        ..channel(3, Some(1), 1)
    };
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(vec![kept])]);
}
