//! What the player of Windows decides without a system call, kept apart to be
//! tested everywhere.

use std::cell::Cell;

use disvoice_client_core::player::PlayerFrame;

/// Oldest version of WebView2 with every refusal we ask of it (July 2023). It
/// updates itself: an older one no longer does.
const OLDEST: u32 = 115;

/// Dots per inch of a screen at 100 %.
const PLAIN_DPI: f64 = 96.0;

/// The oldest version, as WebView2 writes them.
pub(super) fn oldest_version() -> String {
    format!("{OLDEST}.0.0.0")
}

/// Does this version, as WebView2 writes it, do all we ask?
pub(super) fn is_recent_enough(version: &str) -> bool {
    let major = version.split('.').next();
    major
        .and_then(|major| major.parse().ok())
        .is_some_and(|major: u32| major >= OLDEST)
}

/// Is this the address of the player, as our page makes it, and not one of the
/// frames inside it?
pub(super) fn is_the_player(address: &str) -> bool {
    address.starts_with("https://www.youtube.com/embed/")
}

/// What asks WebView2 to run this script of `script`, by its tools protocol.
///
/// Its plain call would run it as if the person had just clicked: asked four
/// times a second where the video is, the page could open windows for ever.
pub(super) fn evaluation(script: &str, clicked: bool) -> String {
    let script = script.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{{\"expression\":\"{script}\",\"userGesture\":{clicked},\"returnByValue\":true}}")
}

/// Does this key, as Windows details it, repeat because it is held? Escape
/// acts once: held, it would leave fullscreen, then close what is behind.
pub(super) fn repeats(details: i32) -> bool {
    details & (1 << 30) != 0
}

/// Rectangle in pixels of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Pixels {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) right: i32,
    pub(super) bottom: i32,
}

/// Where a player given in points lies at this number of dots per inch;
/// `None` for a place that is none. Edges are rounded, not sizes: what is
/// drawn beside the player leaves neither gap nor overlap.
pub(super) fn pixels(frame: PlayerFrame, dpi: u32) -> Option<Pixels> {
    let given = [frame.x, frame.y, frame.width, frame.height];
    if !given.iter().all(|one| one.is_finite()) {
        return None;
    }
    let scale = f64::from(dpi) / PLAIN_DPI;
    let [x, y, width, height] = given.map(f64::from);
    // `as` cuts what does not fit in an i32.
    let edge = |at: f64| (at * scale).round() as i32;
    Some(Pixels {
        left: edge(x),
        top: edge(y),
        right: edge(x + width.max(0.0)),
        bottom: edge(y + height.max(0.0)),
    })
}

/// Tells a link clicked in a frame from what the page opens by itself.
///
/// WebView2 calls "asked by the person" any address opened within seconds of a
/// click: also the frame of an advertisement created just after "play", which
/// must not open the browser. But a link replaces what its frame shows, and
/// the first address of a frame replaces nothing.
#[derive(Default)]
pub(super) struct FrameClicks {
    filled: Cell<bool>,
}

impl FrameClicks {
    /// Is this address, about to open in the frame, a link clicked?
    pub(super) fn is_link(&self, address: &str, by_person: bool, redirected: bool) -> bool {
        // An empty frame waits for its address.
        let filled = self.filled.get();
        self.filled.set(filled || !address.starts_with("about:"));
        filled && by_person && !redirected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: PlayerFrame = PlayerFrame {
        x: 10.0,
        y: 20.5,
        width: 640.0,
        height: 360.0,
    };

    #[test]
    fn the_place_follows_the_scale_of_the_screen() {
        let laid = |left, top, right, bottom| {
            Some(Pixels {
                left,
                top,
                right,
                bottom,
            })
        };
        assert_eq!(pixels(FRAME, 96), laid(10, 21, 650, 381));
        assert_eq!(pixels(FRAME, 120), laid(13, 26, 813, 476));
        assert_eq!(pixels(FRAME, 144), laid(15, 31, 975, 571));
        assert_eq!(pixels(FRAME, 192), laid(20, 41, 1300, 761));
    }

    /// Two places side by side share their edge at every scale.
    #[test]
    fn neighbours_touch_at_every_scale() {
        for dpi in 96..=288 {
            let left = PlayerFrame {
                width: 33.25,
                ..FRAME
            };
            let right = PlayerFrame {
                x: FRAME.x + 33.25,
                ..FRAME
            };
            let (left, right) = (pixels(left, dpi).unwrap(), pixels(right, dpi).unwrap());
            assert_eq!(left.right, right.left, "{dpi}");
        }
    }

    #[test]
    fn a_place_that_is_none_is_ignored() {
        for odd in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                pixels(
                    PlayerFrame {
                        width: odd,
                        ..FRAME
                    },
                    96
                ),
                None
            );
        }
        let negative = PlayerFrame {
            width: -5.0,
            height: -5.0,
            ..FRAME
        };
        let laid = pixels(negative, 96).unwrap();
        assert_eq!((laid.left, laid.top), (laid.right, laid.bottom));
        let far = PlayerFrame {
            x: f32::MAX,
            ..FRAME
        };
        assert_eq!(pixels(far, 96).unwrap().left, i32::MAX);
    }

    /// F538: an old component is refused before anything is asked of it.
    #[test]
    fn an_old_or_odd_version_is_refused() {
        for good in ["115.0.1901.177", "159.0.4000.1", "200.0.0.0 beta"] {
            assert!(is_recent_enough(good), "{good}");
        }
        for bad in ["114.9.9.9", "86.0.616.0", "", "x", "-159.0"] {
            assert!(!is_recent_enough(bad), "{bad}");
        }
        assert!(is_recent_enough(&oldest_version()));
    }

    /// F535: Escape held in the player is a single key.
    #[test]
    fn a_held_key_repeats() {
        // As the first press, then a held one, of Escape (scan code 1).
        assert!(!repeats(0x0001_0001));
        assert!(repeats(0x4001_0001));
    }

    #[test]
    fn a_script_is_asked_without_a_click() {
        assert_eq!(
            evaluation("dv.open(\"-_9bZkp7q19\",50)", false),
            "{\"expression\":\"dv.open(\\\"-_9bZkp7q19\\\",50)\",\
             \"userGesture\":false,\"returnByValue\":true}"
        );
    }

    #[test]
    fn an_advertisement_is_not_the_player() {
        assert!(is_the_player(
            "https://www.youtube.com/embed/dQw4w9WgXcQ?rel=0"
        ));
        assert!(!is_the_player("https://googleads.g.doubleclick.net/embed/"));
        assert!(!is_the_player("about:blank"));
    }

    /// F537: the frame of an advertisement opened just after a click on
    /// "play" does not open the browser; a link clicked later does.
    #[test]
    fn the_first_address_of_a_frame_is_never_a_link() {
        let embed = "https://www.youtube.com/embed/dQw4w9WgXcQ";
        let frame = FrameClicks::default();
        assert!(!frame.is_link("about:blank", true, false));
        assert!(!frame.is_link(embed, true, false));
        assert!(!frame.is_link(embed, true, true));
        assert!(!frame.is_link(embed, false, false));
        assert!(frame.is_link(embed, true, false));
    }
}
