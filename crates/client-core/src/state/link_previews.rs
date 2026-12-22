//! Link previews of the loaded messages (F391): the preview lives with its
//! message. `link_preview_added` sets it, `link_preview_removed` takes it
//! away; a message that is not loaded is left alone, the page that loads
//! it will carry its preview. A history page brings each message with its
//! preview. The settings told to an admin (F398) are kept for the admin
//! menu.

use disvoice_protocol::{ChannelId, LinkPreview, LinkPreviewEvent, LinkPreviewSettings, MessageId};

impl super::ServerState {
    /// Settings of the link previews as the server last told them to me,
    /// an admin (F398); `None` before the first `link_preview_settings`.
    pub fn link_preview_settings(&self) -> Option<&LinkPreviewSettings> {
        self.link_preview_settings.as_ref()
    }

    /// Event of the link previews (protocol 10).
    pub(super) fn link_preview_event(&mut self, event: &LinkPreviewEvent) {
        match event {
            LinkPreviewEvent::LinkPreviewAdded {
                channel_id,
                message_id,
                preview,
            } => self.preview_changed(*channel_id, *message_id, Some(preview.clone())),
            LinkPreviewEvent::LinkPreviewRemoved {
                channel_id,
                message_id,
            } => self.preview_changed(*channel_id, *message_id, None),
            // The preview stays until `link_preview_removed`, which follows;
            // the banner and the cue are those of `app::model::alerts` (F395).
            LinkPreviewEvent::LinkPreviewModerated { .. } => {}
            // Answer to `get_link_preview_settings` and broadcast to the
            // admins: the "Link previews" tab of the admin menu shows them.
            LinkPreviewEvent::LinkPreviewSettings(settings) => {
                self.link_preview_settings = Some(settings.clone());
            }
        }
    }

    /// The preview of a loaded message follows; an unknown channel is not
    /// created for that.
    fn preview_changed(
        &mut self,
        channel_id: ChannelId,
        message_id: MessageId,
        preview: Option<LinkPreview>,
    ) {
        if let Some(chat) = self.chats.get_mut(&channel_id) {
            chat.preview_changed(message_id, preview);
        }
    }
}

/// Previews written by the tests, valid by construction.
#[cfg(test)]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by the tests of `app` (`share`)")
)]
pub(crate) mod fixtures {
    use disvoice_protocol::{
        LinkPreview, PreviewAddress, PreviewContent, PreviewDescription, PreviewHost, PreviewLabel,
        PreviewPicture, PreviewPictureId, PreviewPixels, PreviewTitle, PreviewUrl,
    };

    /// Preview of `url` as written, normalized as `address`, on `host`,
    /// with this content.
    pub(crate) fn preview(
        (url, address): (&str, &str),
        host: &str,
        content: PreviewContent,
    ) -> LinkPreview {
        LinkPreview::new(
            PreviewUrl::new(url).unwrap(),
            PreviewAddress::new(address).unwrap(),
            PreviewHost::new(host).unwrap(),
            content,
        )
        .unwrap()
    }

    /// A picture of the server, `width` by `height`.
    pub(crate) fn picture(id: &str, width: u64, height: u64) -> PreviewPicture {
        PreviewPicture {
            id: PreviewPictureId::new(id).unwrap(),
            width: PreviewPixels::new(width).unwrap(),
            height: PreviewPixels::new(height).unwrap(),
        }
    }

    /// A web page with every field.
    pub(crate) fn page(url: &str, host: &str, title: &str) -> LinkPreview {
        preview(
            (url, url),
            host,
            PreviewContent::Page {
                site_name: Some(PreviewLabel::new("Exemple").unwrap()),
                title: PreviewTitle::new(title).unwrap(),
                description: Some(PreviewDescription::new("Une description.").unwrap()),
                thumbnail: Some(picture("t1", 400, 300)),
            },
        )
    }

    /// A YouTube video.
    pub(crate) fn video(url: &str, host: &str, title: &str) -> LinkPreview {
        preview(
            (url, url),
            host,
            PreviewContent::Video {
                title: PreviewTitle::new(title).unwrap(),
                author: Some(PreviewLabel::new("Une chaîne").unwrap()),
                thumbnail: Some(picture("t2", 320, 180)),
            },
        )
    }

    /// A direct link to an image.
    pub(crate) fn image(url: &str, host: &str) -> LinkPreview {
        preview(
            (url, url),
            host,
            PreviewContent::Image {
                thumbnail: picture("t3", 400, 200),
                picture: picture("p3", 1_600, 800),
            },
        )
    }
}
