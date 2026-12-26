//! Screens in voice, which the measuring engine never gives: the harness
//! shows them in place of its own.

use disvoice_client_core::app::{
    CallBarView, CallStatus, CallView, ChannelKindView, MainView, MosaicShape, MosaicView,
    ParticipantView, ServerView, Slider, SliderView, SpeakingView, TileStage, TileView, VideoId,
    ViewerFeed, ViewerPlace, ViewerView, VoiceBarView, VoiceLinkView, WebcamsView,
};
use disvoice_client_core::i18n::Lang;

use super::harness::{Drawn, chat};

fn participant(server: &ServerView, speaking: SpeakingView) -> ParticipantView {
    let me = &server.members.members[0];
    ParticipantView {
        user: me.user,
        card: me.card,
        name: me.name.clone(),
        monogram: me.monogram.clone(),
        photo: None,
        speaking,
        server_muted: false,
        me: true,
        label: me.name.clone(),
        icons: Vec::new(),
        status: CallStatus::Listening,
    }
}

/// The view as in voice: the channel has a participant, the call bar is there.
pub(super) fn in_voice(drawn: &mut Drawn<'_>, speaking: SpeakingView) {
    drawn.edit(|view| {
        let MainView::Server(server) = &mut view.main else {
            panic!("a server");
        };
        let one = participant(server, speaking);
        let channel = &mut server.groups[0].channels[0];
        channel.kind = ChannelKindView::Voice;
        channel.participants = vec![one];
        view.voice = Some(VoiceBarView {
            server: server.id,
            channel: channel.id,
            place: "voice / measure".into(),
            link: VoiceLinkView::Connected,
            status: "Connected".into(),
        });
        view.call = Some(CallBarView {
            volume: SliderView {
                slider: Slider::Gain,
                label: "Volume".into(),
                value: "50 %".into(),
                permille: 500,
            },
            place: Some("voice / measure".into()),
            watching: None,
        });
    });
}

/// The call view of the thread's channel, where `video` is watched.
pub(super) fn call(server: &mut ServerView, video: VideoId) -> CallView {
    CallView {
        banner: None,
        music_lost: None,
        playing: None,
        channel: chat(server).id,
        title: "voice".into(),
        count: "1".into(),
        participants: vec![participant(server, SpeakingView::Silent)],
        mosaic: Some(MosaicView {
            tiles: vec![tile(server, video)],
            mine: None,
            shape: MosaicShape {
                shares: 1,
                ..MosaicShape::default()
            },
        }),
        webcams: WebcamsView::default(),
    }
}

fn tile(server: &ServerView, video: VideoId) -> TileView {
    TileView {
        stage: TileStage::Video,
        viewer: ViewerView {
            server: server.id,
            video,
            feed: ViewerFeed::Received,
            title: "screen".into(),
            waiting: false,
            status: None,
            watchers: None,
            sound: None,
            large: false,
            slow: false,
            drawn: None,
            place: ViewerPlace::Call,
            bubble: None,
            fullscreen_button: String::new(),
            window_title: String::new(),
            reminder: None,
            window: None,
            lang: Lang::Fr,
        },
        named: false,
        click: None,
        buttons: Vec::new(),
    }
}
