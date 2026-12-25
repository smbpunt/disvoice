//! What the first bytes of an Opus packet say, without decoding it (RFC 6716, 3.1).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Toc {
    pub micros: u32,
    pub stereo: bool,
}

pub fn read(packet: &[u8]) -> Option<Toc> {
    let toc = *packet.first()?;
    let config = toc >> 3;
    let frame = match config {
        0..=11 => [10_000, 20_000, 40_000, 60_000][usize::from(config & 3)],
        12..=15 => [10_000, 20_000][usize::from(config & 1)],
        _ => [2_500, 5_000, 10_000, 20_000][usize::from(config & 3)],
    };
    let count = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u32::from(*packet.get(1)? & 0x3f),
    };
    let micros = frame * count;
    (1..=120_000).contains(&micros).then_some(Toc {
        micros,
        stereo: toc & 4 != 0,
    })
}
