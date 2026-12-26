//! Address of what was played, for whoever wants to open it in their browser
//! (F539).

use disvoice_protocol::VideoId;

/// Page of a video on YouTube, written from its identifier alone.
pub(crate) fn watch_address(video: &VideoId) -> String {
    format!("https://www.youtube.com/watch?v={}", video.as_str())
}
