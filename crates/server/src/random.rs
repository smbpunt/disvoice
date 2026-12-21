//! Cryptographic random draws (challenges, admin token, file tokens).

use disvoice_protocol::{
    ADMIN_TOKEN_BYTES, AdminToken, CHALLENGE_BYTES, Challenge, FILE_TOKEN_BYTES, FileToken,
    PreviewPictureId,
};

/// The system random generator is unavailable.
#[derive(Debug, thiserror::Error)]
#[error("system random generator unavailable: {0}")]
pub struct RandomError(String);

fn random_bytes<const N: usize>() -> Result<[u8; N], RandomError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|error| RandomError(error.to_string()))?;
    Ok(bytes)
}

/// New authentication challenge.
pub(crate) fn challenge() -> Result<Challenge, RandomError> {
    random_bytes::<CHALLENGE_BYTES>().map(Challenge::from_bytes)
}

/// New admin token (F42).
pub(crate) fn admin_token() -> Result<AdminToken, RandomError> {
    random_bytes::<ADMIN_TOKEN_BYTES>().map(AdminToken::from_bytes)
}

/// New file token of a session (F230).
pub(crate) fn file_token() -> Result<FileToken, RandomError> {
    random_bytes::<FILE_TOKEN_BYTES>().map(FileToken::from_bytes)
}

/// New identifier of a picture of a link preview (F388): 32 random
/// hexadecimal characters, telling nothing of the content.
pub(crate) fn preview_picture_id() -> Result<PreviewPictureId, RandomError> {
    let bytes = random_bytes::<16>()?;
    PreviewPictureId::new(hex::encode(bytes)).map_err(|error| RandomError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_differ() {
        assert_ne!(challenge().unwrap(), challenge().unwrap());
        assert_ne!(admin_token().unwrap(), admin_token().unwrap());
        assert_ne!(file_token().unwrap(), file_token().unwrap());
        let id = preview_picture_id().unwrap();
        assert_eq!(id.as_str().len(), 32);
        assert_ne!(id, preview_picture_id().unwrap());
    }
}
