//! Choice of a camera format (F471), pure: the smallest one at or above the
//! wanted size, else the largest; then the frame rate closest to the wanted
//! one, from above.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFormat {
    pub width: u32,
    pub height: u32,
    /// Highest rate of the format.
    pub max_fps: f64,
    /// Pixel format, as a four character code.
    pub code: u32,
}

/// Index of the format to open.
pub fn choose(formats: &[CameraFormat], width: u32, height: u32, fps: f64) -> Option<usize> {
    let pixels = |f: &CameraFormat| u64::from(f.width) * u64::from(f.height);
    let fast = |f: &&(usize, &CameraFormat)| f.1.max_fps + 0.5 >= fps;
    let all: Vec<(usize, &CameraFormat)> = formats.iter().enumerate().collect();
    let pool: Vec<(usize, &CameraFormat)> = if all.iter().any(|f| fast(&f)) {
        all.iter().filter(fast).copied().collect()
    } else {
        all
    };
    // "At or above": the wanted box fits in the format in at least one
    // direction (4:3 at 960x720 is enough for 720p once fitted).
    let above = |f: &CameraFormat| f.width >= width || f.height >= height;
    pool.iter()
        .filter(|(_, f)| above(f))
        .min_by_key(|(_, f)| {
            // Same shape first at equal size.
            let shape = u64::from(f.width) * u64::from(height) != u64::from(f.height) * u64::from(width);
            (pixels(f), shape)
        })
        .or_else(|| pool.iter().max_by_key(|(_, f)| pixels(f)))
        .map(|(index, _)| *index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(width: u32, height: u32) -> CameraFormat {
        CameraFormat {
            width,
            height,
            max_fps: 30.0,
            code: 0,
        }
    }

    #[test]
    fn the_smallest_format_at_or_above() {
        let formats = [format(1920, 1080), format(640, 360), format(1280, 720)];
        assert_eq!(choose(&formats, 1280, 720, 30.0), Some(2));
        assert_eq!(choose(&formats, 854, 480, 30.0), Some(2));
        let formats = [format(1920, 1080), format(640, 360)];
        assert_eq!(choose(&formats, 1280, 720, 30.0), Some(0));
    }

    #[test]
    fn nothing_above_takes_the_largest() {
        let formats = [format(640, 480), format(320, 240)];
        assert_eq!(choose(&formats, 1280, 720, 30.0), Some(0));
        assert_eq!(choose(&[], 1280, 720, 30.0), None);
    }

    #[test]
    fn a_slow_large_format_is_not_chosen() {
        let slow = CameraFormat {
            max_fps: 5.0,
            ..format(1280, 720)
        };
        assert_eq!(choose(&[slow, format(1920, 1080)], 1280, 720, 30.0), Some(1));
        assert_eq!(choose(&[slow], 1280, 720, 30.0), Some(0));
    }
}
