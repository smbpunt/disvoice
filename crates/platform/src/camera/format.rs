//! Which format of a camera is read (F471), and at which rate where it is
//! chosen apart from the format (macOS): pure rules.

use disvoice_client_core::media::{CaptureRequest, FrameSize};

/// A camera slower than this in a format is not worth its definition: many
/// give their largest images raw, at 5 or 10 per second.
const FLUID: f64 = 20.0;

/// Gap between two rates that are the same one, written differently (29.97 and
/// 30, or 30.00003).
const SAME_RATE: f64 = 0.5;

/// Format announced by a camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Format {
    pub(super) size: FrameSize,
    /// Highest rate, in images per second.
    pub(super) max_rate: f64,
}

impl Format {
    /// What this format shows once brought within `bounds`, in pixels: a
    /// picture of another shape, upright for instance, shows less.
    fn shown(&self, bounds: FrameSize) -> u64 {
        self.size.fit_within(bounds).pixels() as u64
    }

    fn is_fluid(&self) -> bool {
        self.max_rate >= FLUID
    }
}

/// Position of the format to read among `formats`: the smallest of those that
/// show as much as any other once reduced to the request, hence the one just
/// above, or the largest if none is above. At the same size, the one whose rate
/// is just enough. `None` without any format.
pub(super) fn choose(formats: &[Format], request: CaptureRequest) -> Option<usize> {
    let any_fluid = formats.iter().any(Format::is_fluid);
    let usable = || {
        let all = formats.iter().enumerate();
        all.filter(move |(_, format)| format.is_fluid() || !any_fluid)
    };
    let shown = |format: &Format| format.shown(request.max_size);
    let best = usable().map(|(_, format)| shown(format)).max()?;
    // The rounding of the reduction costs a few pixels: 2 % of tolerance.
    let enough = usable().filter(|(_, format)| shown(format) * 50 >= best * 49);
    let wanted = f64::from(request.frame_rate);
    let cost = |format: &Format| {
        let missing = (wanted - SAME_RATE - format.max_rate).max(0.0);
        let excess = (format.max_rate - wanted - SAME_RATE).max(0.0);
        (format.size.pixels(), missing, excess)
    };
    enough
        .min_by(|(_, a), (_, b)| {
            cost(a)
                .partial_cmp(&cost(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(position, _)| position)
}

/// Rates a format accepts, in images per second.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RateRange {
    pub(super) min: f64,
    pub(super) max: f64,
}

/// Rate to ask of a format: any other value than one it announces is an error,
/// which on macOS ends the application.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rate {
    /// The highest one of the range at this position, as the camera writes it.
    TopOf(usize),
    /// The rate wanted, inside a range.
    Wanted,
}

/// Rate closest to `wanted` among `ranges`: just below, or above if what is
/// below is not [`FLUID`], the surplus being left out ([`Film`]). `None`
/// without a range: the camera keeps its own.
///
/// [`Film`]: super::instant::Film
#[cfg(any(target_os = "macos", test))]
pub(super) fn rate(ranges: &[RateRange], wanted: u32) -> Option<Rate> {
    let wanted = f64::from(wanted);
    let same = |range: &RateRange| (range.max - wanted).abs() <= SAME_RATE;
    if let Some(position) = ranges.iter().position(same) {
        return Some(Rate::TopOf(position));
    }
    if ranges.iter().any(|r| r.min <= wanted && wanted <= r.max) {
        return Some(Rate::Wanted);
    }
    let by_top = |a: &(usize, &RateRange), b: &(usize, &RateRange)| a.1.max.total_cmp(&b.1.max);
    let below = ranges.iter().enumerate().filter(|(_, r)| r.max < wanted);
    let below = below.max_by(by_top);
    let above = ranges.iter().enumerate().filter(|(_, r)| r.max > wanted);
    below
        .filter(|(_, range)| range.max >= FLUID)
        .or_else(|| above.min_by(by_top))
        .or(below)
        .map(|(position, _)| Rate::TopOf(position))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::VideoDefinition::{self, P480, P720, P1080};

    use super::*;

    fn request(definition: VideoDefinition) -> CaptureRequest {
        CaptureRequest {
            max_size: FrameSize::of(definition),
            frame_rate: 30,
        }
    }

    fn at(width: u32, height: u32, max_rate: f64) -> Format {
        let size = FrameSize::new(width, height).unwrap();
        Format { size, max_rate }
    }

    /// Size read for each definition.
    fn read(sizes: &[(u32, u32)]) -> [(u32, u32); 3] {
        let formats: Vec<_> = sizes.iter().map(|(w, h)| at(*w, *h, 30.0)).collect();
        [P480, P720, P1080].map(|definition| sizes[choose(&formats, request(definition)).unwrap()])
    }

    /// F471: the formats of a MacBook Pro M3 (T165), upright, square and 4:3
    /// ones included.
    #[test]
    fn a_wide_picture_is_read_in_the_format_just_above() {
        let sizes = [
            (1920, 1080),
            (1280, 720),
            (1080, 1920),
            (1760, 1328),
            (640, 480),
            (1328, 1760),
            (1552, 1552),
        ];
        assert_eq!(read(&sizes), [(1280, 720), (1280, 720), (1920, 1080)]);
    }

    /// F471: a 4:3 camera is neither stretched nor cropped: the format that
    /// fills the height is enough.
    #[test]
    fn a_4_3_camera_is_read_in_4_3() {
        let sizes = [(1600, 1200), (320, 240), (640, 480), (960, 720)];
        assert_eq!(read(&sizes), [(640, 480), (960, 720), (1600, 1200)]);
    }

    /// F471: 720p asked of a camera that has 1080p and 360p only.
    #[test]
    fn without_the_definition_the_format_above_is_read_never_the_one_below() {
        let sizes = [(640, 360), (1920, 1080)];
        assert_eq!(read(&sizes), [(1920, 1080); 3]);
    }

    /// F471: nothing above: the largest.
    #[test]
    fn with_nothing_above_the_largest_is_read() {
        assert_eq!(read(&[(320, 240), (640, 360)]), [(640, 360); 3]);
        assert_eq!(read(&[(1080, 1920), (1280, 720)])[2], (1280, 720));
        assert_eq!(choose(&[], request(P720)), None);
    }

    #[test]
    fn a_format_too_slow_is_left_unless_there_is_no_other() {
        let raw = at(1280, 720, 10.0);
        let formats = [raw, at(640, 360, 30.0), at(1920, 1080, 30.0)];
        assert_eq!(choose(&formats, request(P720)), Some(2));
        assert_eq!(choose(&[at(640, 360, 7.5), raw], request(P720)), Some(1));
        // A little under 30, the definition wins.
        let formats = [at(1920, 1080, 25.0), at(1280, 720, 30.0)];
        assert_eq!(choose(&formats, request(P1080)), Some(0));
    }

    /// The formats of an iPhone come twice, up to 30 then up to 60.
    #[test]
    fn at_the_same_size_the_rate_just_enough_is_read() {
        let formats = [10.0, 60.0, 29.97, 24.0].map(|rate| at(1280, 720, rate));
        assert_eq!(choose(&formats, request(P720)), Some(2));
        assert_eq!(choose(&formats[..2], request(P720)), Some(1));
        // The same rate written twice: the first one.
        let formats = [30.000_03, 30.0, 29.97].map(|rate| at(1280, 720, rate));
        assert_eq!(choose(&formats, request(P720)), Some(0));
    }

    #[test]
    fn the_rate_asked_is_always_one_the_camera_announces() {
        let range = |min, max| RateRange { min, max };
        let fixed = |rates: &[f64]| {
            let ranges: Vec<_> = rates.iter().map(|rate| range(*rate, *rate)).collect();
            rate(&ranges, 30)
        };
        assert_eq!(rate(&[range(15.0, 30.0)], 30), Some(Rate::TopOf(0)));
        assert_eq!(rate(&[range(1.0, 29.97)], 30), Some(Rate::TopOf(0)));
        assert_eq!(rate(&[range(1.0, 60.0)], 30), Some(Rate::Wanted));
        assert_eq!(fixed(&[15.0, 24.0, 60.0]), Some(Rate::TopOf(1)));
        // Too slow below: above, one image in two left out.
        assert_eq!(fixed(&[10.0, 120.0, 60.0]), Some(Rate::TopOf(2)));
        assert_eq!(fixed(&[7.5, 10.0]), Some(Rate::TopOf(1)));
        // OBS Virtual Camera.
        assert_eq!(fixed(&[60.0]), Some(Rate::TopOf(0)));
        assert_eq!(fixed(&[]), None);
    }
}
