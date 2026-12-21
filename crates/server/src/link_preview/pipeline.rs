//! One load of a preview (F384 to F390, F404, F408 to F410, F413): what
//! the site answers decides. A YouTube link asks the fixed oEmbed address,
//! never the page (F410). Otherwise the first bytes of the answer tell a
//! picture (a direct link, streamed to `files/tmp/` within `max_file_bytes`
//! then re-encoded) from a page (read in memory within 1 MiB). The
//! thumbnail of a card is a second load, through the whole check of
//! `outbound/` again and with its own deadline (F408); it failing gives a
//! card without thumbnail, unless a limit of F390 was passed: then no
//! preview at all.
//!
//! Before each connection (the link, every redirect, the thumbnail and its
//! redirects), once the addresses of that step are known, the load asks
//! the queue to let it connect there (`Gate`, F421): a closed domain is
//! never contacted (F422), and a site that does not answer is struck in
//! its own domain. The deadline of a load runs from the end of its wait in
//! the queue and covers its later waits.

use std::net::IpAddr;

use tokio::io::AsyncWriteExt;
use url::Url;

use super::gate::{Gate, Granted};
use super::limits::Domain;
use super::link::Link;
use super::picture::{self, Download, Encoded, Output, PictureError, Pictures, Usage};
use super::reading::{self, Card, Reading, STATUS_OK};
use super::settings::PreviewSettings;
use super::{page, youtube};
use crate::announce::Announced;
use crate::files::{DiskBlobs, SIGNATURE_BYTES};
use crate::outbound::{Deadline, Outbound, OutboundError, Response, Rules, Step};

/// What a load gives.
#[derive(Debug)]
pub(crate) enum Fetched {
    /// A page or a video, with its thumbnail if one was obtained.
    Card {
        card: Card,
        thumbnail: Option<Encoded>,
    },
    /// A direct link to an image.
    Image {
        thumbnail: Encoded,
        picture: Encoded,
    },
}

/// The body of a link.
enum Body {
    /// A picture, downloaded.
    Picture(Download),
    /// A page, read.
    Page(Reading),
}

/// Why a load gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadFailure {
    /// The connection or the answer failed.
    Outbound(OutboundError),
    /// Its addresses stayed busy until its deadline (F421).
    Waited,
    /// A step reached a closed domain: no connection (F422).
    DomainClosed,
    /// The page has no title, or the oEmbed answer is not readable.
    NoCard,
    /// The picture of a direct link gives nothing.
    Picture(PictureError),
    /// The downloaded file could not be written.
    Disk,
}

impl From<OutboundError> for LoadFailure {
    fn from(error: OutboundError) -> Self {
        Self::Outbound(error)
    }
}

impl From<PictureError> for LoadFailure {
    fn from(error: PictureError) -> Self {
        Self::Picture(error)
    }
}

impl LoadFailure {
    /// Did the load pass a limit of F390 (size, deadline, redirects)? Then
    /// a failed thumbnail takes the whole preview with it.
    fn passes_limits(self) -> bool {
        matches!(
            self,
            Self::Outbound(
                OutboundError::TooLarge | OutboundError::Deadline | OutboundError::Redirects
            )
        )
    }

    /// Did the site itself not answer (connection, deadline, TLS)? Such
    /// failures close its domain when repeated (F422).
    pub(crate) fn is_site_failure(self) -> bool {
        matches!(
            self,
            Self::Outbound(
                OutboundError::Connection | OutboundError::Deadline | OutboundError::Tls
            )
        )
    }
}

/// The settings a load runs under, read when its demand came.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    /// The link of the message.
    pub(crate) link: Link,
    /// Blocked domains (F398).
    pub(crate) settings: PreviewSettings,
    /// Largest picture downloaded (F390).
    pub(crate) max_file_bytes: u64,
}

impl Job {
    /// The domain of its link (F421, F422).
    pub(crate) fn domain(&self) -> Domain {
        Domain::of(self.link.host().as_str())
    }
}

/// What loads need: the outbound client, the temporary folder, the
/// decoder, and the addresses of the server itself (F405).
#[derive(Clone)]
pub(crate) struct Loader {
    outbound: Outbound,
    blobs: DiskBlobs,
    pictures: Pictures,
    /// The public address the server announces.
    announced: Announced,
    /// The addresses it listens on.
    listening: Vec<IpAddr>,
}

impl Loader {
    /// The loader of a server that announces `announced` and listens on
    /// `listening`; an unspecified address is no address of its own (its
    /// interfaces are private or announced, F405).
    pub(crate) fn new(
        outbound: Outbound,
        blobs: DiskBlobs,
        (announced, listening): (Announced, [IpAddr; 2]),
    ) -> Self {
        let listening = listening.into_iter().filter(|a| !a.is_unspecified());
        Self {
            outbound,
            blobs,
            pictures: Pictures::new(),
            announced,
            listening: listening.collect(),
        }
    }

    /// The rules of a load: the blocked domains, and the server's own
    /// addresses as they are now (F405, S6). Never `Rules::none()`.
    fn rules(&self, settings: &PreviewSettings) -> Rules {
        let mut own = self.listening.clone();
        if let Some(announced) = *self.announced.borrow() {
            own.push(announced.ip());
        }
        let settings = settings.clone();
        Rules::new(move |name| settings.blocks(name), own)
    }

    /// Opens `target`, then for each step (the target, every redirect):
    /// waits for the queue, connects. The answer, and the domain of the
    /// step that gave it.
    async fn open(
        &self,
        target: &Url,
        rules: &Rules,
        gate: &Gate,
    ) -> Result<(Response, Domain), LoadFailure> {
        let deadline = Deadline::start();
        let mut opened = self.outbound.open(target.as_str(), rules, deadline).await?;
        loop {
            let domain = Domain::of(&opened.host());
            let addresses = opened.addresses().iter();
            let addresses = addresses
                .map(|address| address.socket_addr().ip())
                .collect();
            let granted = deadline.run(gate.cleared(domain.clone(), addresses)).await;
            match granted.map_err(|_| LoadFailure::Waited)? {
                Granted::Connect => {}
                Granted::Closed => return Err(LoadFailure::DomainClosed),
            }
            let step = match opened.send_once().await {
                Ok(step) => step,
                Err(error) => {
                    if LoadFailure::from(error).is_site_failure() {
                        gate.struck(domain).await;
                    }
                    return Err(error.into());
                }
            };
            match step {
                Step::Response(response) => return Ok((*response, domain)),
                Step::Redirect(next) => opened = next,
            }
        }
    }

    /// Loads the preview of `job`.
    pub(crate) async fn load(&self, job: &Job, gate: &Gate) -> Result<Fetched, LoadFailure> {
        let rules = self.rules(&job.settings);
        if let Some(oembed) = youtube::oembed_request(&job.link) {
            let (response, domain) = self.open(&oembed, &rules, gate).await?;
            let reading = gate.watch(domain, read_oembed(response)).await?;
            return self.card(job, reading, (&rules, gate)).await;
        }
        let (response, domain) = self.open(job.link.target(), &rules, gate).await?;
        let body = self.body(response, job.max_file_bytes);
        match gate.watch(domain, body).await? {
            Body::Picture(download) => {
                match self.pictures.reencode(download, Usage::DirectLink).await? {
                    Output::DirectLink { thumbnail, picture } => {
                        Ok(Fetched::Image { thumbnail, picture })
                    }
                    Output::Card(_) => Err(LoadFailure::Picture(PictureError::Unencodable)),
                }
            }
            Body::Page(reading) => self.card(job, reading, (&rules, gate)).await,
        }
    }

    /// The body of the link: a picture downloaded, or a page read.
    async fn body(&self, mut response: Response, max: u64) -> Result<Body, LoadFailure> {
        if picture::is_picture(response.peek(SIGNATURE_BYTES).await?) {
            return Ok(Body::Picture(self.download(response, max).await?));
        }
        Ok(Body::Page(read_page(response).await?))
    }

    /// The card of `reading`, with its thumbnail if it has one.
    async fn card(
        &self,
        job: &Job,
        reading: Reading,
        (rules, gate): (&Rules, &Gate),
    ) -> Result<Fetched, LoadFailure> {
        let thumbnail = match reading.thumbnail {
            None => None,
            Some(address) => match self.thumbnail(job, &address, (rules, gate)).await {
                Ok(thumbnail) => Some(thumbnail),
                Err(failure) if failure.passes_limits() => return Err(failure),
                Err(_) => None,
            },
        };
        Ok(Fetched::Card {
            card: reading.card,
            thumbnail,
        })
    }

    /// The thumbnail at `address`, an untrusted address read in the page
    /// or the oEmbed answer, loaded like a link (F404, F405, F408).
    async fn thumbnail(
        &self,
        job: &Job,
        address: &Url,
        (rules, gate): (&Rules, &Gate),
    ) -> Result<Encoded, LoadFailure> {
        let (mut response, domain) = self.open(address, rules, gate).await?;
        let body = async {
            if !picture::is_picture(response.peek(SIGNATURE_BYTES).await?) {
                return Err(LoadFailure::Picture(PictureError::NotAPicture));
            }
            self.download(response, job.max_file_bytes).await
        };
        let download = gate.watch(domain, body).await?;
        match self.pictures.reencode(download, Usage::Card).await? {
            Output::Card(thumbnail) => Ok(thumbnail),
            Output::DirectLink { .. } => Err(LoadFailure::Picture(PictureError::Unencodable)),
        }
    }

    /// Streams the body to a new file of the temporary folder, within
    /// `max` bytes (F390); the file is erased whatever happens (F413).
    async fn download(&self, response: Response, max: u64) -> Result<Download, LoadFailure> {
        let (file, path) = self
            .blobs
            .download_file()
            .await
            .map_err(|_| LoadFailure::Disk)?;
        let download = Download::new(path);
        let limit = usize::try_from(max).unwrap_or(usize::MAX);
        write_body(file, response, limit).await?;
        Ok(download)
    }
}

/// Writes the body of `response` to `file`, closed on return.
async fn write_body(
    mut file: tokio::fs::File,
    response: Response,
    limit: usize,
) -> Result<(), LoadFailure> {
    let mut chunks = response.into_chunks(limit);
    while let Some(chunk) = chunks.next_chunk().await? {
        file.write_all(&chunk)
            .await
            .map_err(|_| LoadFailure::Disk)?;
    }
    file.flush().await.map_err(|_| LoadFailure::Disk)
}

/// Reads a page of at most 1 MiB (F390, F419).
async fn read_page(response: Response) -> Result<Reading, LoadFailure> {
    let page_url = response.final_url().clone();
    let content_type = response.content_type().map(str::to_owned);
    let body = response.read_to_end(page::MAX_PAGE_BYTES).await?;
    let loaded = reading::Response {
        status: STATUS_OK,
        content_type: content_type.as_deref(),
        body: &body,
    };
    page::read(&page_url, &loaded).ok_or(LoadFailure::NoCard)
}

/// Reads the oEmbed answer of YouTube, of at most 64 KiB (F410).
async fn read_oembed(response: Response) -> Result<Reading, LoadFailure> {
    let content_type = response.content_type().map(str::to_owned);
    let body = response.read_to_end(youtube::MAX_OEMBED_BYTES).await?;
    let loaded = reading::Response {
        status: STATUS_OK,
        content_type: content_type.as_deref(),
        body: &body,
    };
    youtube::read(&loaded).ok_or(LoadFailure::NoCard)
}
