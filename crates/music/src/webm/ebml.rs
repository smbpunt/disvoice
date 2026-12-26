//! Numbers and headers of EBML (RFC 8794), read from bytes already received.
//! `None` everywhere means that more bytes are needed.

use super::WebmError;

/// Longest identifier, in bytes: that of Matroska.
const ID_BYTES: usize = 4;

/// Header of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Header {
    /// Identifier, its length marker included, as in the specification.
    pub(super) id: u32,
    /// Announced size of what follows; `None`: "unknown".
    pub(super) size: Option<u64>,
    /// Bytes of the header itself, 2 to 12.
    pub(super) length: usize,
}

/// Header at the start of `bytes`.
pub(super) fn header(bytes: &[u8]) -> Result<Option<Header>, WebmError> {
    let Some(first) = bytes.first() else {
        return Ok(None);
    };
    let id_length = first.leading_zeros() as usize + 1;
    if id_length > ID_BYTES {
        return Err(WebmError::Malformed("identifier"));
    }
    let Some((id, rest)) = bytes.split_at_checked(id_length) else {
        return Ok(None);
    };
    let id = id.iter().fold(0, |id, byte| (id << 8) | u32::from(*byte));
    Ok(variable(rest)?.map(|(size, size_length)| Header {
        id,
        size,
        length: id_length + size_length,
    }))
}

/// Number of variable length at the start of `bytes`, and its length, 1 to 8.
/// The number is `None` when all its bits are set: "unknown", for a size.
pub(super) fn variable(bytes: &[u8]) -> Result<Option<(Option<u64>, usize)>, WebmError> {
    let Some(first) = bytes.first() else {
        return Ok(None);
    };
    let length = first.leading_zeros() as usize + 1;
    if length > 8 {
        return Err(WebmError::Malformed("size"));
    }
    let Some(bytes) = bytes.get(..length) else {
        return Ok(None);
    };
    // 7 useful bits per byte: 56 at most.
    let useful = (1_u64 << (7 * length)) - 1;
    let number = unsigned(bytes) & useful;
    Ok(Some(((number != useful).then_some(number), length)))
}

/// Big-endian number of at most 8 bytes; the first ones of a longer one are
/// lost.
pub(super) fn unsigned(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |number, byte| (number << 8) | u64::from(*byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_every_length() {
        for (bytes, number, length) in [
            (&[0x81][..], Some(1), 1),
            (&[0x80, 9], Some(0), 1),
            (&[0xff], None, 1),
            (&[0x40, 0x02], Some(2), 2),
            (&[0x7f, 0xff], None, 2),
            (&[0x7f, 0xfe], Some(0x3ffe), 2),
            (&[1, 0, 0, 0, 0, 0, 0, 5], Some(5), 8),
            (
                &[1, 255, 255, 255, 255, 255, 255, 254],
                Some((1 << 56) - 2),
                8,
            ),
            (&[1, 255, 255, 255, 255, 255, 255, 255], None, 8),
        ] {
            assert_eq!(variable(bytes), Ok(Some((number, length))), "{bytes:?}");
            for cut in 0..length {
                assert_eq!(variable(&bytes[..cut]), Ok(None), "{bytes:?}");
            }
        }
        assert_eq!(variable(&[0]), Err(WebmError::Malformed("size")));
    }

    #[test]
    fn headers_are_read_whole_or_not_at_all() {
        let bytes = [0x1f, 0x43, 0xb6, 0x75, 0x40, 0x02, 0xe7];
        let wanted = Header {
            id: 0x1f43_b675,
            size: Some(2),
            length: 6,
        };
        assert_eq!(header(&bytes), Ok(Some(wanted)));
        for cut in 0..6 {
            assert_eq!(header(&bytes[..cut]), Ok(None), "{cut}");
        }
        let short = Header {
            id: 0xa3,
            size: Some(1),
            length: 2,
        };
        assert_eq!(header(&[0xa3, 0x81]), Ok(Some(short)));
        for first in [0x08, 0x01, 0x00] {
            let refused = Err(WebmError::Malformed("identifier"));
            assert_eq!(header(&[first, 0, 0, 0, 0, 0x81]), refused);
        }
    }
}
