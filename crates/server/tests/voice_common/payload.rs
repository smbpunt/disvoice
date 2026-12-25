//! Fake voice frames, which say who sent them.

use disvoice_protocol::UserId;

use super::FRAME_BYTES;

/// Verifiable fake payload: sender identifier, frame number,
/// then padding up to a realistic size.
pub fn synthetic_payload(sender: UserId, sequence: u64) -> Vec<u8> {
    let mut payload = Vec::with_capacity(FRAME_BYTES);
    payload.extend_from_slice(&sender.get().to_be_bytes());
    payload.extend_from_slice(&sequence.to_be_bytes());
    payload.resize(FRAME_BYTES, 0xA5);
    payload
}

/// Sender declared in a fake payload.
pub fn payload_sender(payload: &[u8]) -> Option<u64> {
    let bytes: [u8; 8] = payload.get(..8)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

/// Number declared in a fake payload.
pub fn payload_sequence(payload: &[u8]) -> Option<u64> {
    let bytes: [u8; 8] = payload.get(8..16)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}
