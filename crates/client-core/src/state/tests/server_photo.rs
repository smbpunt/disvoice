//! The picture of the server in its state (F363, F366): said by
//! `welcome`, replaced live, hidden while the server disables it.

use disvoice_protocol::{AvatarId, DirectEvent, FeatureState, ServerFeatures, ServerMessage};

use super::*;

fn photo(id: Option<&str>) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::ServerPhotoChanged {
        photo: id.map(|id| AvatarId::new(id).unwrap()),
    })
}

fn photo_feature(server_photo: FeatureState) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
        features: ServerFeatures {
            server_photo,
            ..ServerFeatures::default()
        },
    })
}

/// F363, F366: `welcome` says the picture, `server_photo_changed` replaces
/// or removes it; disabled, the server has none to show.
#[test]
fn the_picture_follows_welcome_and_its_changes() {
    let mut said = welcome();
    said.server.photo = Some(AvatarId::new("s1").unwrap());
    let mut server = ServerState::from_welcome(&said);
    assert_eq!(server.server_photo().map(AvatarId::as_str), Some("s1"));
    server.apply(&photo(Some("s2")));
    assert_eq!(server.server_photo().map(AvatarId::as_str), Some("s2"));
    server.apply(&photo_feature(FeatureState::Disabled));
    assert_eq!(server.server_photo(), None);
    server.apply(&photo_feature(FeatureState::Enabled));
    assert_eq!(server.server_photo().map(AvatarId::as_str), Some("s2"));
    server.apply(&photo(None));
    assert_eq!(server.server_photo(), None);
}
