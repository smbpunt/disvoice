//! What the page is told: calls of its `dv` functions, made here only, from
//! typed values. No text of a person or of the server ever enters them.

use disvoice_client_core::player::{PlayerMute, PlayerOrder, PlayerSetup, PlayerSound};

/// Gives the page its video; asked by [`PageMessage::Loaded`].
///
/// [`PageMessage::Loaded`]: disvoice_client_core::player::PageMessage::Loaded
pub(super) fn open(setup: &PlayerSetup) -> String {
    // A `VideoId` is 11 characters among `A-Z a-z 0-9 _ -`: nothing in it can
    // close the text it is put in.
    let video = setup.video.as_str();
    let PlayerSound { volume, mute } = setup.sound;
    let muted = mute == PlayerMute::On;
    format!("dv.open(\"{video}\",{},{muted})", volume.percent())
}

/// Passes this order on.
pub(super) fn order(order: PlayerOrder) -> String {
    match order {
        PlayerOrder::Play => "dv.play()".to_owned(),
        PlayerOrder::Pause => "dv.pause()".to_owned(),
        PlayerOrder::Seek(to) => format!("dv.seek({})", to.as_secs_f64()),
        PlayerOrder::SetSpeed(speed) => {
            format!("dv.speed({})", f64::from(speed.percent()) / 100.0)
        }
        PlayerOrder::Mute => "dv.mute()".to_owned(),
        PlayerOrder::Unmute => "dv.unmute()".to_owned(),
        PlayerOrder::Sample => "dv.sample()".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use disvoice_client_core::player::PlayerVolume;
    use disvoice_protocol::{PlaybackSpeed, VideoId};

    use super::*;
    use crate::player::PAGE;

    fn scripts() -> Vec<(String, &'static str)> {
        let setup = |mute| PlayerSetup {
            video: VideoId::new("-_9bZkp7q19").unwrap(),
            sound: PlayerSound {
                volume: PlayerVolume::from_level(0.5),
                mute,
            },
        };
        let (heard, muted) = (setup(PlayerMute::Off), setup(PlayerMute::On));
        let place = Duration::from_millis(61_250);
        vec![
            (open(&heard), "dv.open(\"-_9bZkp7q19\",50,false)"),
            (open(&muted), "dv.open(\"-_9bZkp7q19\",50,true)"),
            (order(PlayerOrder::Play), "dv.play()"),
            (order(PlayerOrder::Pause), "dv.pause()"),
            (order(PlayerOrder::Seek(place)), "dv.seek(61.25)"),
            (
                order(PlayerOrder::SetSpeed(PlaybackSpeed::Faster)),
                "dv.speed(1.25)",
            ),
            (order(PlayerOrder::Mute), "dv.mute()"),
            (order(PlayerOrder::Unmute), "dv.unmute()"),
            (order(PlayerOrder::Sample), "dv.sample()"),
        ]
    }

    /// Each order calls a function the page really has.
    #[test]
    fn each_order_is_a_function_of_the_page() {
        for (script, expected) in scripts() {
            assert_eq!(script, expected);
            let name = &script[3..script.find('(').unwrap()];
            assert!(PAGE.contains(&format!("    {name}: function (")), "{name}");
        }
    }

    /// F537: nothing that could leave the text of the call is a video.
    #[test]
    fn a_hostile_identifier_is_no_video() {
        for text in [
            "\",0);alert(\"",
            "aaaaaaaaaa\"",
            "aaaaaaaaa\\\"",
            "</script>aa",
        ] {
            assert!(VideoId::new(text).is_err(), "{text}");
        }
    }
}
