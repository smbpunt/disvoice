//! GIFs built for the tests of the drop folder: solid frames placed on a
//! logical screen, indexed frames (palettes, transparency, interlacing),
//! metadata, and headers announcing more than they hold.

/// A frame: its place on the logical screen and its one colour.
#[derive(Clone, Copy)]
pub(super) struct Patch {
    pub(super) left: u16,
    pub(super) top: u16,
    pub(super) width: u16,
    pub(super) height: u16,
    pub(super) rgba: [u8; 4],
}

impl Patch {
    /// A frame of one colour filling a screen of these sides.
    pub(super) fn full(width: u16, height: u16, rgba: [u8; 4]) -> Self {
        Self {
            left: 0,
            top: 0,
            width,
            height,
            rgba,
        }
    }

    fn frame(&self) -> gif::Frame<'static> {
        let pixels = usize::from(self.width) * usize::from(self.height);
        let mut rgba = self.rgba.repeat(pixels);
        let mut frame = gif::Frame::from_rgba_speed(self.width, self.height, &mut rgba, 10);
        frame.left = self.left;
        frame.top = self.top;
        frame
    }
}

/// A GIF of logical screen `screen`, one frame per patch.
pub(super) fn gif(screen: (u16, u16), patches: &[Patch]) -> Vec<u8> {
    let frames: Vec<_> = patches.iter().map(Patch::frame).collect();
    indexed(screen, &[], &frames)
}

/// A GIF of logical screen `screen`, its global palette `global` (RGB, none
/// if empty), and these frames, written as they are.
pub(super) fn indexed(screen: (u16, u16), global: &[u8], frames: &[gif::Frame<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, screen.0, screen.1, global).unwrap();
        for frame in frames {
            encoder.write_frame(frame).unwrap();
        }
    }
    out
}

/// A GIF whose XMP metadata holds `metadata` bytes, before one red frame.
pub(super) fn with_xmp(metadata: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 4, 4, &[]).unwrap();
        let xmp = vec![b'x'; metadata];
        let blocks: [&[u8]; 2] = [b"XMP DataXMP", &xmp];
        encoder
            .write_raw_extension(gif::AnyExtension(0xFF), &blocks)
            .unwrap();
        encoder
            .write_frame(&Patch::full(4, 4, [255, 0, 0, 255]).frame())
            .unwrap();
    }
    out
}

/// The bytes of a GIF of screen `screen` whose first frame announces
/// `frame` (sides), with almost no pixel data after: what a decoder
/// allocating on the announced sides would allocate.
pub(super) fn announcing(screen: (u16, u16), frame: (u16, u16)) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&screen.0.to_le_bytes());
    bytes.extend_from_slice(&screen.1.to_le_bytes());
    // Global palette of 2 colours, black and white.
    bytes.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
    bytes.push(0x2C);
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes.extend_from_slice(&frame.0.to_le_bytes());
    bytes.extend_from_slice(&frame.1.to_le_bytes());
    // No local palette; LZW code size 2, one short block, the trailer.
    bytes.extend_from_slice(&[0, 2, 2, 0x4C, 0x01, 0, 0x3B]);
    bytes
}
